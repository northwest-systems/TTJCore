#!/usr/bin/env python3
"""TTJCore 外側ランナー（リファレンス実装）。

TTJCore コアは「状態・契約・イベントの永続コア」であり、プロセスを起動しない。
このランナーはコアの *外側* で次を代行する（GYUMU / CI / 自作オーケストレーターへ差し替え可能）:

  計画投入 -> work brief 注入 -> 担当モデル実装 -> finding report / work done 記録
  -> 独立検証 -> 差し戻し -> (必要なら) 上位モデルへエスカレーション

Python 3.10+ / 標準ライブラリのみ。Windows / Linux 両対応。
"""
from __future__ import annotations

import abc
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import uuid
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Callable, Mapping, Optional, Sequence

if __name__ == "__main__":
    from runner import main

    sys.exit(main())


# ---------------------------------------------------------------------------
# TTJCore クライアント（薄いラッパー。リトライ 0 回）
# ---------------------------------------------------------------------------
class TtjCoreError(RuntimeError):
    """ttjcore CLI が非 0 で終了した。リトライはせず呼び出し側へ返す。"""

    def __init__(self, args: Sequence[str], returncode: int, stderr: str, stdout: str = ""):
        self.cli_args = list(args)
        self.returncode = returncode
        self.stderr = stderr.strip()
        self.stdout = stdout.strip()
        super().__init__(f"ttjcore {' '.join(args[:3])} failed ({returncode}): {self.stderr or self.stdout}")


@dataclass
class FindingResult:
    id: str
    duplicate: bool
    raw: str


class TtjCoreClient:
    """実機 `ttjcore` を呼び出す薄いクライアント。

    - 各コマンドは 1 回だけ実行する（自動リトライなし）。`retries` は常に 0。
    - `success_calls` / `failed_calls` で CLI 呼び出し回数を計測する。
    - `home` を渡すとその Core プロファイル（TTJCORE_HOME）を使う。
    """

    def __init__(self, binary: str | os.PathLike[str], home: str | os.PathLike[str] | None = None,
                 timeout: float = 60.0):
        self.binary = str(binary)
        self.home = str(home) if home is not None else None
        self.timeout = timeout
        self.success_calls = 0
        self.failed_calls = 0
        self.retries = 0  # 設計上 0 固定（リトライ機構を持たない）

    # -- 低レベル ----------------------------------------------------------
    def _env(self) -> dict[str, str]:
        env = dict(os.environ)
        if self.home:
            env["TTJCORE_HOME"] = self.home
        return env

    def run(self, *args: str, check: bool = True) -> str:
        proc = subprocess.run(
            [self.binary, *args], capture_output=True, text=True, encoding="utf-8",
            env=self._env(), timeout=self.timeout,
        )
        if proc.returncode != 0:
            self.failed_calls += 1
            if check:
                raise TtjCoreError(args, proc.returncode, proc.stderr, proc.stdout)
            return proc.stdout
        self.success_calls += 1
        return proc.stdout

    def call(self, method: str, params: Mapping[str, Any], check: bool = True) -> dict[str, Any]:
        """`ttjcore call METHOD --params JSON` を実行し result を返す。"""
        out = self.run("call", method, "--params", json.dumps(params, ensure_ascii=False), check=check)
        try:
            payload = json.loads(out)
        except json.JSONDecodeError:
            return {}
        if not isinstance(payload, dict) or "error" in payload:
            return {}
        return payload.get("result", payload)

    # -- コマンド ----------------------------------------------------------
    def ensure(self) -> None:
        self.run("ensure")

    def stop(self) -> None:
        self.run("stop", check=False)

    def ensure_project(self, project_id: str, name: str, actor: str) -> None:
        items = self.call("project.list", {}).get("items", [])
        if any(i.get("record", {}).get("id") == project_id for i in items):
            return
        self.call("project.create", {"actor": [actor], "record": {"id": project_id, "name": name}})

    def ensure_worker(self, worker_id: str, name: str, actor: str) -> None:
        items = self.call("worker.list", {}).get("items", [])
        if any(i.get("record", {}).get("id") == worker_id for i in items):
            return
        self.call("worker.create", {"actor": [actor], "record": {"id": worker_id, "name": name}})

    def quick_start(self, project: str, worker: str, title: str, criteria: Sequence[str],
                    exclusions: Sequence[str] = (), permissions: Sequence[str] = (),
                    noask: bool = False) -> dict[str, str]:
        args = ["work", "quick-start", "--project", project, "--worker", worker, "--title", title]
        for c in criteria:
            args += ["--criteria", c]
        for e in exclusions:
            args += ["--exclusion", e]
        for p in permissions:
            args += ["--permission", p]
        if noask:
            args.append("--noask")
        brief = json.loads(self.run(*args, "--json"))
        return {kind: brief[kind]["record"]["id"] for kind in ("task", "ticket", "job")}

    def brief(self, ticket_or_job: str) -> str:
        return self.run("work", "brief", ticket_or_job)

    def done(self, job: str, actor: str, result: str, artifacts: Sequence[str] = (),
             complete_task: bool = True) -> str:
        args = ["work", "done", job, "--actor", actor, "--result", result]
        for a in artifacts:
            args += ["--artifact", a]
        if complete_task:
            args.append("--complete-task")
        return self.run(*args)

    def block(self, job: str, actor: str, kind: str, reason: str, question: str | None = None) -> str:
        if question:
            reason = f"{reason}. {question}"
        return self.run("work", "block", job, "--actor", actor, "--category", kind, "--reason", reason)

    def finding_report(self, project: str, actor: str, kind: str, summary: str,
                       paths: Sequence[str] = (), detail: str | None = None,
                       ticket: str | None = None) -> FindingResult:
        args = ["finding", "report", "--project", project, "--actor", actor, "--kind", kind,
                "--summary", summary]
        for path in paths:
            args += ["--path", path]
        if detail:
            args += ["--detail", detail]
        if ticket:
            args += ["--ticket", ticket]
        out = self.run(*args, "--json")
        response = json.loads(out)
        return FindingResult(id=response["finding"]["record"]["id"], duplicate=response["duplicate"], raw=out)

    def finding_list(self, project: str) -> list[dict[str, Any]]:
        out = self.run("finding", "list", "--project", project, "--json")
        return json.loads(out).get("items", [])

    def snapshot(self, ticket_or_job: str) -> dict[str, Any]:
        return self.call("ticket.snapshot", {"id": ticket_or_job})

    def watch_upsert(self, project: str, actor: str, kind: str, target: str,
                     ticket_id: str | None = None, **extra: Any) -> dict[str, Any]:
        params: dict[str, Any] = {"actor": [actor], "project": project, "kind": kind, "target": target}
        if ticket_id:
            params["ticket"] = ticket_id
        params.update(extra)
        return self.call("watch.upsert", params)


# ---------------------------------------------------------------------------
# データ型
# ---------------------------------------------------------------------------
@dataclass
class StageSpec:
    """計画 1 ステージ = TTJCore の Task/Ticket/Job 1 組。"""
    title: str
    criteria: list[str]
    exclusions: list[str] = field(default_factory=list)
    permissions: list[str] = field(default_factory=list)
    noask: bool = False
    workspace: Optional[str] = None  # VerifierAdapter へ渡す diff / ワークスペース


@dataclass
class AgentOutcome:
    result: str = ""
    artifacts: list[str] = field(default_factory=list)
    # 各 finding: {"kind": "issue|proposal", "summary": str, "detail": str?, "paths": [path,...]}
    findings: list[dict[str, Any]] = field(default_factory=list)
    blocked_question: Optional[str] = None  # 設定されたら推測続行せず ambiguity で停止


@dataclass
class VerifyOutcome:
    passed: bool
    missing: list[str] = field(default_factory=list)       # 未達の完了条件
    unauthorized: list[str] = field(default_factory=list)  # 許可外の変更
    feedback: str = ""


# ---------------------------------------------------------------------------
# 差し替えポイント
# ---------------------------------------------------------------------------
class AgentAdapter(abc.ABC):
    """実装担当モデルの呼び出し方。任意のコーディングエージェント CLI や API に差し替える。"""

    name: str = "agent"

    @abc.abstractmethod
    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome: ...


class VerifierAdapter(abc.ABC):
    """独立検証。FIDEL / テストスイート / レビューア等に差し替える。"""

    @abc.abstractmethod
    def verify(self, work_summary: Mapping[str, Any], diff_or_workspace: Optional[str]) -> VerifyOutcome: ...


class EscalationPolicy(abc.ABC):
    """差し戻し上限と上位モデルへの切替条件。"""

    @abc.abstractmethod
    def should_escalate(self, attempt: int, verify_outcome: VerifyOutcome) -> bool: ...

    def max_attempts(self) -> int:
        """1 ステージの総試行回数上限。"""
        return 4


class ThresholdEscalationPolicy(EscalationPolicy):
    """`escalate_after` 回連続で FAIL したら上位へ。総試行は `total_attempts` 回まで。"""

    def __init__(self, escalate_after: int = 2, total_attempts: int = 4):
        self.escalate_after = escalate_after
        self.total_attempts = total_attempts

    def should_escalate(self, attempt: int, verify_outcome: VerifyOutcome) -> bool:
        return (not verify_outcome.passed) and attempt >= self.escalate_after

    def max_attempts(self) -> int:
        return self.total_attempts


class AgentError(RuntimeError):
    pass


class SubprocessAgentAdapter(AgentAdapter):
    """任意の外部 CLI にプロンプトを stdin で渡し、構造化 JSON 応答を受ける。

    期待する stdout の JSON:
        {"result": str, "artifacts": [str], "findings": [{...}], "blocked_question": str|null}
    stdin には {"brief": ..., "stage": {...}} の JSON を渡す。
    """

    def __init__(self, command: Sequence[str], name: str = "subprocess", timeout: float = 600.0,
                 cwd: str | None = None):
        self.command = list(command)
        self.name = name
        self.timeout = timeout
        self.cwd = cwd

    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        payload = json.dumps({
            "brief": brief_text,
            "stage": {"title": stage_spec.title, "criteria": stage_spec.criteria,
                      "exclusions": stage_spec.exclusions, "permissions": stage_spec.permissions},
        }, ensure_ascii=False)
        proc = subprocess.run(self.command, input=payload, capture_output=True, text=True,
                              encoding="utf-8", timeout=self.timeout, cwd=self.cwd)
        if proc.returncode != 0:
            raise AgentError(f"{self.name} exited {proc.returncode}: {proc.stderr.strip()[:300]}")
        try:
            data = json.loads(proc.stdout)
        except json.JSONDecodeError as exc:
            raise AgentError(f"{self.name} returned non-JSON output: {exc}") from exc
        return AgentOutcome(
            result=str(data.get("result", "")),
            artifacts=[str(a) for a in data.get("artifacts", [])],
            findings=list(data.get("findings", [])),
            blocked_question=data.get("blocked_question"),
        )


class MockAgentAdapter(AgentAdapter):
    """テスト用。`script` は AgentOutcome の列、または (brief, stage, call_index) -> AgentOutcome。
    列を使い切ったら最後の要素を繰り返す。"""

    def __init__(self, script: Sequence[AgentOutcome] | Callable[[str, StageSpec, int], AgentOutcome],
                 name: str = "mock-agent"):
        self.script = script
        self.name = name
        self.calls: list[tuple[str, StageSpec]] = []

    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        index = len(self.calls)
        self.calls.append((brief_text, stage_spec))
        if callable(self.script):
            return self.script(brief_text, stage_spec, index)
        return self.script[min(index, len(self.script) - 1)]


class MockVerifierAdapter(VerifierAdapter):
    """テスト用。`outcomes` を順に返す（使い切ったら最後を繰り返す）。"""

    def __init__(self, outcomes: Sequence[VerifyOutcome]):
        self.outcomes = list(outcomes)
        self.calls: list[Mapping[str, Any]] = []

    def verify(self, work_summary: Mapping[str, Any], diff_or_workspace: Optional[str]) -> VerifyOutcome:
        index = len(self.calls)
        self.calls.append(work_summary)
        return self.outcomes[min(index, len(self.outcomes) - 1)]


class _PassThroughVerifier(VerifierAdapter):
    def verify(self, work_summary: Mapping[str, Any], diff_or_workspace: str | None) -> VerifyOutcome:
        return VerifyOutcome(passed=True)


# ---------------------------------------------------------------------------
# ランナー
# ---------------------------------------------------------------------------
@dataclass
class StageReport:
    title: str
    job: str = ""
    ticket: str = ""
    status: str = "pending"  # done | blocked | failed
    attempts: int = 0
    agents_used: list[str] = field(default_factory=list)
    artifacts: list[str] = field(default_factory=list)
    block_question: Optional[str] = None


@dataclass
class RunSummary:
    cli_success: int = 0
    cli_failures: int = 0
    cli_retries: int = 0
    artifacts: list[str] = field(default_factory=list)
    findings_reported: int = 0
    findings_duplicates_suppressed: int = 0
    escalated: bool = False
    blocked: bool = False
    stages: list[StageReport] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return json.loads(json.dumps(self, default=lambda o: o.__dict__))


class ExternalRunner:
    """計画投入から検証・差し戻しまでを一気通貫で実行する。

    注意: `work done` は Job を終端状態にするため、独立検証 PASS 後に 1 回だけ記録する。
    Finding は実装直後（検証前）に記録する（重複は TTJCore 側で抑止される）。
    """

    def __init__(self, client: TtjCoreClient, agent: AgentAdapter, verifier: VerifierAdapter,
                 escalation_agent: AgentAdapter | None = None,
                 policy: EscalationPolicy | None = None,
                 project: str = "pj-runner01-1", worker: str = "wkr-runner001",
                 actor: str = "wkr-runner001"):
        self.client = client
        self.agent = agent
        self.verifier = verifier
        self.escalation_agent = escalation_agent
        self.policy = policy or ThresholdEscalationPolicy()
        self.project = project
        self.worker = worker
        self.actor = actor

    def run(self, plan: Sequence[StageSpec], project_name: str = "external-runner") -> RunSummary:
        c = self.client
        summary = RunSummary()
        c.ensure()
        c.ensure_project(self.project, project_name, self.actor)
        c.ensure_worker(self.worker, "external-runner-worker", self.actor)
        try:
            for spec in plan:
                report = self._run_stage(spec, summary)
                summary.stages.append(report)
                if report.status != "done":
                    summary.blocked = summary.blocked or report.status == "blocked"
                    break  # 後続は前提が崩れるため安全停止
        finally:
            summary.cli_success = c.success_calls
            summary.cli_failures = c.failed_calls
            summary.cli_retries = c.retries
        return summary

    def _run_stage(self, spec: StageSpec, summary: RunSummary) -> StageReport:
        c = self.client
        ids = c.quick_start(self.project, self.worker, spec.title, spec.criteria,
                            spec.exclusions, spec.permissions, spec.noask)
        report = StageReport(title=spec.title, job=ids["job"], ticket=ids["ticket"])
        brief = c.brief(ids["job"])
        current: AgentAdapter = self.agent
        feedback = ""
        max_attempts = self.policy.max_attempts()
        last: AgentOutcome | None = None

        for attempt in range(1, max_attempts + 1):
            report.attempts = attempt
            report.agents_used.append(current.name)
            prompt = brief if not feedback else f"{brief}\n\n## 差し戻しフィードバック\n{feedback}"
            outcome = current.implement(prompt, spec)
            last = outcome

            for f in outcome.findings:
                res = c.finding_report(
                    self.project, self.actor, f.get("kind", "issue"), f["summary"],
                    paths=f.get("paths", []), detail=f.get("detail"), ticket=ids["ticket"])
                if res.duplicate:
                    summary.findings_duplicates_suppressed += 1
                else:
                    summary.findings_reported += 1

            if outcome.blocked_question:
                # 推測続行しない: ambiguity で安全停止し、人間/上位モデルの回答を待つ
                c.block(ids["job"], self.actor, "ambiguity",
                        f"曖昧さのため停止: {spec.title}", outcome.blocked_question)
                report.status = "blocked"
                report.block_question = outcome.blocked_question
                return report

            work_summary = {"title": spec.title, "criteria": spec.criteria, "result": outcome.result,
                            "artifacts": outcome.artifacts, "attempt": attempt, "agent": current.name}
            verdict = self.verifier.verify(work_summary, spec.workspace)
            if verdict.passed and not verdict.missing and not verdict.unauthorized:
                c.done(ids["job"], self.actor, outcome.result, outcome.artifacts, complete_task=True)
                report.status = "done"
                report.artifacts = list(outcome.artifacts)
                summary.artifacts.extend(outcome.artifacts)
                return report

            feedback = verdict.feedback or "; ".join(
                [f"未達: {m}" for m in verdict.missing] + [f"許可外: {u}" for u in verdict.unauthorized])
            if (current is self.agent and self.escalation_agent is not None
                    and self.policy.should_escalate(attempt, verdict)):
                current = self.escalation_agent
                summary.escalated = True

        # 上限超過: 完了扱いにせず defect で停止（Job は blocked のまま人間/上位が判断）
        c.block(ids["job"], self.actor, "defect",
                f"独立検証が {max_attempts} 回で PASS せず", feedback[:500] or None)
        report.status = "failed"
        return report


# ---------------------------------------------------------------------------
# デモ
# ---------------------------------------------------------------------------
_DEMO_SUBPROCESS_AGENT = (
    "import json,sys;d=json.load(sys.stdin);"
    "print(json.dumps({'result':'subprocess agent handled: '+d['stage']['title'],"
    "'artifacts':['file:docs/subprocess-note.md'],'findings':[]}))"
)


def default_ttjcore_path() -> Path:
    exe = "ttjcore.exe" if os.name == "nt" else "ttjcore"
    return Path(__file__).resolve().parents[2] / "target" / "debug" / exe


def run_demo(binary: str | os.PathLike[str]) -> dict[str, Any]:
    home = tempfile.mkdtemp(prefix="ttjcore-runner-demo-")
    client = TtjCoreClient(binary, home)
    shared_finding = {"kind": "issue", "summary": "旧 API が未使用のまま残っている",
                      "paths": ["src/legacy.py"], "detail": "スコープ外のため記録のみ"}
    weak = MockAgentAdapter([
        AgentOutcome("初回実装（テスト不足）", ["file:src/feature.py"], [shared_finding]),
        AgentOutcome("再実装（まだ不足）", ["file:src/feature.py"], [shared_finding]),
    ], name="weak-model")
    strong = MockAgentAdapter([AgentOutcome("上位モデルが修正", ["file:src/feature.py", "file:tests/test_feature.py"])],
                              name="strong-model")
    verifier = MockVerifierAdapter([
        VerifyOutcome(False, missing=["テストが無い"], feedback="テストを追加してください"),
        VerifyOutcome(False, missing=["テストが無い"], feedback="まだテストがありません"),
        VerifyOutcome(True),
        VerifyOutcome(True),
    ])
    plan = [StageSpec("機能Aを実装", ["機能Aが動く", "テストがある"], exclusions=["src/legacy.py"]),
            StageSpec("メモを作成", ["メモがある"])]

    class Router(AgentAdapter):
        """ステージ 2 だけ SubprocessAgentAdapter に振る例。"""
        name = "weak-model"

        def __init__(self):
            self.sub = SubprocessAgentAdapter([sys.executable, "-c", _DEMO_SUBPROCESS_AGENT], name="subprocess")

        def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
            if stage_spec.title == "メモを作成":
                return self.sub.implement(brief_text, stage_spec)
            return weak.implement(brief_text, stage_spec)

    try:
        runner = ExternalRunner(client, Router(), verifier, escalation_agent=strong,
                                policy=ThresholdEscalationPolicy(escalate_after=2, total_attempts=4))
        return runner.run(plan).to_dict()
    finally:
        client.stop()
        shutil.rmtree(home, ignore_errors=True)


def _run_demo_cli(binary: str) -> int:
    if not Path(binary).exists() and shutil.which(binary) is None:
        print(f"ttjcore binary not found: {binary}", file=sys.stderr)
        return 1
    result = run_demo(binary)
    print(json.dumps(result, ensure_ascii=False, indent=2))
    ok = (not result["blocked"] and all(s["status"] == "done" for s in result["stages"])
          and result["cli_retries"] == 0)
    return 0 if ok else 1


def _load_plan(path: Path, workdir: Path) -> tuple[dict[str, str], list[StageSpec]]:
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    fields = ("project", "worker", "actor")
    if not isinstance(data, dict) or any(
        not isinstance(data.get(key), str) or not data[key].strip() for key in fields
    ):
        raise ValueError("計画の project、worker、actor には空でない文字列が必要です")
    if not isinstance(data.get("stages"), list) or not data["stages"]:
        raise ValueError("計画の stages には 1 件以上のステージが必要です")

    stages = []
    for index, item in enumerate(data["stages"], 1):
        try:
            if not isinstance(item, dict):
                raise ValueError("オブジェクトが必要です")
            stage = StageSpec(**item)
            if not isinstance(stage.title, str) or not stage.title.strip():
                raise ValueError("title には空でない文字列が必要です")
            for key in ("criteria", "exclusions", "permissions"):
                values = getattr(stage, key)
                if not isinstance(values, list) or not all(isinstance(value, str) for value in values):
                    raise ValueError(f"{key} には文字列の配列が必要です")
            if not isinstance(stage.noask, bool):
                raise ValueError("noask には真偽値が必要です")
            if stage.workspace is not None:
                if not isinstance(stage.workspace, str) or not stage.workspace.strip():
                    raise ValueError("workspace にはディレクトリのパスが必要です")
                stage.workspace = str((workdir / stage.workspace).resolve())
            stages.append(stage)
        except (TypeError, ValueError) as exc:
            raise ValueError(f"stages[{index - 1}]: {exc}") from exc
    return {key: data[key] for key in fields}, stages


def main(argv: Sequence[str] | None = None) -> int:
    from adapters import CommandVerifierAdapter, MODEL_ALIASES, PRESETS, resolve_agent_spec

    parser = argparse.ArgumentParser(description="TTJCore external runner (reference implementation)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--demo", action="store_true", help="モックでエンドツーエンドのデモを実行")
    mode.add_argument("--list-presets", action="store_true", help="既定プリセットとモデルの別名を表示")
    mode.add_argument("--plan", type=Path, help="JSON 計画を実行")
    parser.add_argument("--preset", choices=PRESETS, default="codex", help="使用するプリセット（既定 codex）")
    parser.add_argument("--agent", help="担当エージェントの provider:model または cmd:command")
    escalation = parser.add_mutually_exclusive_group()
    escalation.add_argument("--escalation", help="上位エージェントの provider:model または cmd:command")
    escalation.add_argument("--no-escalation", action="store_true", help="上位エージェントへの切替を無効化")
    parser.add_argument("--verify-cmd", help="各試行後にシェルで実行する検証コマンド")
    parser.add_argument("--workdir", type=Path, default=Path("."), help="エージェントの作業ディレクトリ")
    parser.add_argument("--home", type=Path, help="TTJCore のプロファイルディレクトリ")
    parser.add_argument("--binary", "--ttjcore", help="ttjcore バイナリ（既定 target/debug/ttjcore）")
    parser.add_argument("--escalate-after", type=int, default=2, help="上位切替までの検証失敗回数")
    parser.add_argument("--max-attempts", type=int, default=4, help="1 ステージあたりの最大試行回数")
    parser.add_argument("--codex-sandbox", help="Codex のサンドボックスモード")
    parser.add_argument("--dry-run", action="store_true", help="計画とコマンドのプレビューを表示")
    args = parser.parse_args(argv)

    if args.dry_run and args.plan is None:
        parser.error("--dry-run requires --plan")
    if args.list_presets:
        print(json.dumps({"presets": PRESETS, "model_aliases": MODEL_ALIASES}, ensure_ascii=False, indent=2))
        return 0
    binary = args.binary or str(default_ttjcore_path())
    if args.demo:
        return _run_demo_cli(binary)
    if args.plan is None:
        parser.print_help()
        return 2
    if min(args.escalate_after, args.max_attempts) < 1:
        parser.error("--escalate-after and --max-attempts must be positive")
    if args.verify_cmd is not None and not args.verify_cmd.strip():
        parser.error("--verify-cmd requires a command")

    workdir = args.workdir.resolve()
    preset = PRESETS[args.preset]
    agent_spec = args.agent if args.agent is not None else preset["agent"]
    escalation_spec = args.escalation if args.escalation is not None else preset["escalation"]
    try:
        plan_fields, stages = _load_plan(args.plan, workdir)
        agent = resolve_agent_spec(agent_spec, workdir, codex_sandbox=args.codex_sandbox)
        upper = (resolve_agent_spec(escalation_spec, workdir, codex_sandbox=args.codex_sandbox)
                 if not args.no_escalation else None)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))

    warning = "--verify-cmd が指定されていないため、独立検証を省略します"
    verifier = (CommandVerifierAdapter(args.verify_cmd, workdir) if args.verify_cmd is not None
                else _PassThroughVerifier())
    if args.dry_run:
        def preview(adapter, spec: str) -> dict[str, Any]:
            command = adapter.command if isinstance(adapter, SubprocessAgentAdapter) else adapter.command()
            return {"spec": spec, "name": adapter.name, "argv": command, "cwd": str(workdir)}

        configuration = {
            "preset": args.preset,
            "agent": preview(agent, agent_spec),
            "escalation": preview(upper, escalation_spec) if upper is not None else None,
            "verifier": {"command": verifier.command, "shell": True, "default_cwd": str(workdir)}
            if isinstance(verifier, CommandVerifierAdapter) else {"warning": warning},
            "workdir": str(workdir),
            "binary": binary,
            "home": str(args.home) if args.home is not None else None,
            "escalate_after": args.escalate_after,
            "max_attempts": args.max_attempts,
            "plan": {**plan_fields, "stages": [asdict(stage) for stage in stages]},
        }
        print(json.dumps(configuration, ensure_ascii=False, indent=2))
        return 0

    if not workdir.is_dir():
        parser.error(f"作業ディレクトリが見つかりません: {workdir}")
    if args.verify_cmd is None:
        print(f"警告: {warning}", file=sys.stderr)
    client = TtjCoreClient(binary, args.home)
    policy = ThresholdEscalationPolicy(args.escalate_after, args.max_attempts)
    runner = ExternalRunner(client, agent, verifier, escalation_agent=upper, policy=policy, **plan_fields)
    try:
        result = runner.run(stages)
    except (AgentError, TtjCoreError, OSError, subprocess.TimeoutExpired) as exc:
        print(str(exc), file=sys.stderr)
        return 1
    print(json.dumps(result.to_dict(), ensure_ascii=False, indent=2))
    return 0 if all(stage.status == "done" for stage in result.stages) else 1
