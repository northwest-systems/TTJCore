"""外側ランナーの自動テスト（実機 ttjcore を一時ホームで起動して検証）。

実行:
    python -m unittest discover -s examples/external-runner -v
バイナリは環境変数 TTJCORE_BIN、未指定なら target/debug/ttjcore(.exe) を使う。
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

from runner import (  # noqa: E402
    AgentError, AgentOutcome, ExternalRunner, MockAgentAdapter, MockVerifierAdapter, StageSpec,
    SubprocessAgentAdapter, ThresholdEscalationPolicy, TtjCoreClient, VerifyOutcome,
    default_ttjcore_path,
)
from adapters import (  # noqa: E402
    MODEL_ALIASES, OUTCOME_JSON_SCHEMA, PRESETS, AgyAgentAdapter, ClaudeAgentAdapter,
    CodexAgentAdapter, CommandVerifierAdapter, parse_outcome_json, resolve_agent_spec,
)


def _binary() -> str:
    return os.environ.get("TTJCORE_BIN") or str(default_ttjcore_path())


class RunnerTestBase(unittest.TestCase):
    def setUp(self) -> None:
        binary = _binary()
        if not Path(binary).exists():
            self.skipTest(f"ttjcore binary not found: {binary} (cargo build first)")
        self.home = tempfile.mkdtemp(prefix="ttjcore-runner-test-")
        self.client = TtjCoreClient(binary, self.home)
        self.addCleanup(self._cleanup)

    def _cleanup(self) -> None:
        self.client.stop()
        shutil.rmtree(self.home, ignore_errors=True)

    def make_runner(self, agent, verifier, escalation=None, policy=None) -> ExternalRunner:
        return ExternalRunner(self.client, agent, verifier, escalation_agent=escalation, policy=policy)

    @staticmethod
    def ok_verifier() -> MockVerifierAdapter:
        return MockVerifierAdapter([VerifyOutcome(True)])


class RunnerTests(RunnerTestBase):
    def test_1_normal_completion(self) -> None:
        agent = MockAgentAdapter([AgentOutcome("機能Aを実装した", ["file:src/a.py", "file:tests/test_a.py"])])
        runner = self.make_runner(agent, self.ok_verifier())
        summary = runner.run([StageSpec("機能A", ["Aが動く"])])

        self.assertEqual(summary.stages[0].status, "done")
        self.assertEqual(summary.cli_retries, 0)
        self.assertEqual(summary.cli_failures, 0)
        self.assertFalse(summary.escalated)
        # brief が実装担当へ注入されている（CLI 手打ち不要）
        brief_text, _ = agent.calls[0]
        self.assertIn("Aが動く", brief_text)
        self.assertIn(summary.stages[0].job, brief_text)
        # result と artifacts が分離保存されている
        snap = self.client.snapshot(summary.stages[0].job)
        job = snap["job"]["record"]
        self.assertEqual(job["status"], "completed")
        self.assertEqual(job["result"], "機能Aを実装した")
        evidence = job["evidence"]
        self.assertEqual(len(evidence), 2)
        self.assertTrue(all(item.startswith("art-") for item in evidence))
        self.assertEqual(sorted(self.client.call("artifact.get", {"id": item})["record"]["uri"]
                                for item in evidence), ["file:src/a.py", "file:tests/test_a.py"])
        self.assertEqual(snap["ticket"]["record"]["jobs"][0]["evidence"], evidence)

    def test_2_finding_duplicate_suppressed(self) -> None:
        finding = {"kind": "issue", "summary": "スコープ外の旧コードを発見",
                   "paths": ["src/legacy.py"], "detail": "対応は別チケット"}
        agent = MockAgentAdapter([AgentOutcome("実装", ["file:x"], [finding, dict(finding)])])
        summary = self.make_runner(agent, self.ok_verifier()).run([StageSpec("S", ["c"])])

        self.assertEqual(summary.findings_reported, 1)
        self.assertEqual(summary.findings_duplicates_suppressed, 1)
        project_findings = self.client.finding_list("pj-runner01-1")
        self.assertEqual(len(project_findings), 1)
        # TTJCore 側が 2 回目に duplicate を返すことを直接確認
        again = self.client.finding_report("pj-runner01-1", "wkr-runner001", "issue",
                                           finding["summary"], paths=finding["paths"],
                                           ticket=summary.stages[0].ticket)
        self.assertTrue(again.duplicate)

    def test_3_verify_fail_then_escalate_then_pass(self) -> None:
        weak = MockAgentAdapter([AgentOutcome("弱モデル案", ["file:w"])], name="weak")
        strong = MockAgentAdapter([AgentOutcome("上位モデル修正", ["file:s"])], name="strong")
        verifier = MockVerifierAdapter([
            VerifyOutcome(False, missing=["テスト不足"], feedback="テストを足して"),
            VerifyOutcome(False, unauthorized=["src/other.py"], feedback="許可外の変更を戻して"),
            VerifyOutcome(True),
        ])
        runner = self.make_runner(weak, verifier, strong, ThresholdEscalationPolicy(2, 4))
        summary = runner.run([StageSpec("T", ["c"])])

        stage = summary.stages[0]
        self.assertEqual(stage.status, "done")
        self.assertTrue(summary.escalated)
        self.assertEqual(stage.agents_used, ["weak", "weak", "strong"])
        self.assertEqual(len(weak.calls), 2)
        self.assertEqual(len(strong.calls), 1)
        # 差し戻しフィードバックが次の試行へ渡る
        self.assertIn("テストを足して", weak.calls[1][0])
        self.assertIn("許可外の変更を戻して", strong.calls[0][0])
        self.assertEqual(summary.cli_retries, 0)
        job = self.client.snapshot(stage.job)["job"]["record"]
        self.assertEqual(job["status"], "completed")
        self.assertEqual(job["result"], "上位モデル修正")

    def test_3b_no_escalation_before_threshold(self) -> None:
        weak = MockAgentAdapter([AgentOutcome("r", ["file:w"])], name="weak")
        strong = MockAgentAdapter([AgentOutcome("r2")], name="strong")
        verifier = MockVerifierAdapter([VerifyOutcome(False, missing=["m"]), VerifyOutcome(True)])
        summary = self.make_runner(weak, verifier, strong, ThresholdEscalationPolicy(3, 4)).run(
            [StageSpec("T", ["c"])])
        self.assertEqual(summary.stages[0].status, "done")
        self.assertFalse(summary.escalated)
        self.assertEqual(len(strong.calls), 0)

    def test_3c_exhausted_attempts_block_as_defect(self) -> None:
        agent = MockAgentAdapter([AgentOutcome("r")])
        verifier = MockVerifierAdapter([VerifyOutcome(False, missing=["m"], feedback="no")])
        summary = self.make_runner(agent, verifier, None, ThresholdEscalationPolicy(2, 2)).run(
            [StageSpec("T", ["c"])])
        self.assertEqual(summary.stages[0].status, "failed")
        job = self.client.snapshot(summary.stages[0].ticket)["job"]
        self.assertEqual(job["record"]["status"], "blocked")
        self.assertEqual(job["record"]["block"], "defect")

    def test_4_ambiguity_blocks_safely(self) -> None:
        agent = MockAgentAdapter([AgentOutcome(blocked_question="どちらの仕様ですか？")])
        verifier = self.ok_verifier()
        plan = [StageSpec("曖昧な依頼", ["c"]), StageSpec("後続", ["c"])]
        summary = self.make_runner(agent, verifier).run(plan)

        self.assertTrue(summary.blocked)
        self.assertEqual(len(summary.stages), 1)  # 後続ステージへ進まない
        self.assertEqual(summary.stages[0].status, "blocked")
        self.assertEqual(len(agent.calls), 1)       # 推測して再実行しない
        self.assertEqual(len(verifier.calls), 0)    # 検証・完了記録もしない
        snap = self.client.snapshot(summary.stages[0].ticket)
        self.assertEqual(snap["job"]["record"]["status"], "blocked")
        self.assertNotIn("result", snap["job"]["record"])
        self.assertEqual(snap["job"]["record"]["block"], "ambiguity")

    def test_5_subprocess_adapter_and_watch(self) -> None:
        script = ("import json,sys;d=json.load(sys.stdin);"
                  "print(json.dumps({'result':'ok '+d['stage']['title'],'artifacts':['file:o.txt']}))")
        agent = SubprocessAgentAdapter([sys.executable, "-c", script])
        summary = self.make_runner(agent, self.ok_verifier()).run([StageSpec("外部CLI", ["c"])])
        self.assertEqual(summary.stages[0].status, "done")
        self.assertEqual(summary.artifacts, ["file:o.txt"])
        watch = self.client.watch_upsert("pj-runner01-1", "wkr-runner001", "github_ci", "pipeline-1",
                                         ticket_id=summary.stages[0].ticket)
        self.assertTrue(watch)


_SHIM = '''
import json
import sys
from pathlib import Path

script = Path(__file__)
options = json.loads(script.with_suffix(".json").read_text(encoding="utf-8"))
args = sys.argv[1:]
stdin = sys.stdin.buffer.read().decode("utf-8")
schema_flag = "--output-schema" if "--output-schema" in args else "--json-schema"
schema_arg = args[args.index(schema_flag) + 1]
schema_file = None if schema_arg.startswith("{") else Path(schema_arg)
schema = json.loads(schema_file.read_text(encoding="utf-8") if schema_file else schema_arg)
trace = dict(args=args, stdin=stdin, schema=schema, cwd=str(Path.cwd()))
with script.with_suffix(".log").open("a", encoding="utf-8") as log:
    log.write(json.dumps(trace) + "\\n")

if options.get("error"):
    sys.stderr.write("shim failure")
    sys.exit(options["error"])
if options.get("marker"):
    Path(options["marker"]).touch()
if "output_file" in options:
    out_file = Path(args[args.index("-o") + 1])
    out_file.write_text(json.dumps(options["output_file"], ensure_ascii=False), encoding="utf-8")
sys.stdout.buffer.write(options.get("stdout", "").encode("utf-8"))
'''

_OUTCOME = {
    "result": "実装結果",
    "artifacts": ["file:note.txt"],
    "findings": [{"kind": "issue", "summary": "未使用の旧ファイル", "paths": ["legacy.txt"]}],
    "blocked_question": "どちらの仕様ですか？",
}
_EXAMPLE = Path(__file__).resolve().parent


def _shim(directory: Path, name: str, **options) -> tuple[list[str], Path]:
    script = directory / f"{name}.py"
    script.write_text(_SHIM, encoding="utf-8")
    script.with_suffix(".json").write_text(json.dumps(options), encoding="utf-8")
    return [sys.executable, str(script)], script.with_suffix(".log")


def _read_trace(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]


class AdapterTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix="external-runner-shim-")
        self.addCleanup(temp.cleanup)
        self.workdir = Path(temp.name).resolve()
        self.stage = StageSpec("実装ステージ", ["動く"])
        self.brief = "作業ブリーフ"

    def assert_prompt(self, prompt: str) -> None:
        for text in (self.brief, self.stage.title, "Do not invoke the ttjcore CLI",
                     "blocked_question", "findings", "Return only"):
            self.assertIn(text, prompt)

    def test_presets_and_resolver(self) -> None:
        expected = {
            "codex": ("gpt-6-luna", "gpt-6.2-sol"),
            "claude": ("haiku", "opus"),
            "agy": ("claude-sonnet-5-5-medium", "gemini-4-neon-high"),
        }
        self.assertEqual(set(PRESETS), set(expected))
        for provider, models in expected.items():
            with self.subTest(provider=provider), patch.dict(os.environ, {f"{provider.upper()}_BIN": sys.executable}):
                resolved = [resolve_agent_spec(PRESETS[provider][tier], self.workdir)
                            for tier in ("agent", "escalation")]
                self.assertEqual(tuple(agent.model for agent in resolved), models)
                self.assertEqual(resolved[0].command()[0], sys.executable)
                self.assertEqual(resolve_agent_spec(f"{provider}:custom-model", self.workdir).model,
                                 "custom-model")
                for alias, model in MODEL_ALIASES[provider].items():
                    self.assertEqual(resolve_agent_spec(f"{provider}:{alias}", self.workdir).model, model)
        custom = resolve_agent_spec('cmd:tool "two words"', self.workdir)
        self.assertEqual(custom.command, ["tool", "two words"])
        with self.assertRaises(ValueError):
            resolve_agent_spec("unknown:model", self.workdir)

    def test_parse_outcome_json(self) -> None:
        outcome_json = json.dumps(_OUTCOME, ensure_ascii=False)
        for text in (outcome_json, f"diagnostic {{oops}}\n```json\n{outcome_json}\n```\n"):
            self.assertEqual(parse_outcome_json(text), AgentOutcome(**_OUTCOME))
        for fields in ({"artifacts": [1]}, {"findings": [{"kind": "unknown", "summary": "x", "paths": []}]},
                       {"findings": [{"kind": "issue", "summary": "x"}]}, {"blocked_question": False},
                       {"unexpected": "field"}):
            with self.subTest(fields=fields), self.assertRaises(AgentError):
                parse_outcome_json(json.dumps({**_OUTCOME, **fields}))
        with self.assertRaises(AgentError):
            parse_outcome_json('{"result":"missing required fields"}')
        with self.assertRaises(AgentError):
            parse_outcome_json(json.dumps([_OUTCOME]))

    def test_codex_output_file_and_default_approval(self) -> None:
        binary, trace_path = _shim(self.workdir, "codex", output_file=_OUTCOME, stdout="diagnostic")
        agent = CodexAgentAdapter("gpt-6-luna", self.workdir, binary)
        self.assertEqual(agent.implement(self.brief, self.stage), AgentOutcome(**_OUTCOME))
        trace, = _read_trace(trace_path)
        schema, out = Path(trace["args"][-4]), Path(trace["args"][-2])
        self.assertEqual(trace["args"], [
            "exec", "-C", str(self.workdir), "-m", "gpt-6-luna", "--approve-for-me",
            "--output-schema", str(schema), "-o", str(out), "-",
        ])
        self.assertEqual(trace["schema"], OUTCOME_JSON_SCHEMA)
        self.assertEqual(Path(trace["cwd"]), self.workdir)
        self.assert_prompt(trace["stdin"])
        self.assertFalse(schema.exists())
        self.assertFalse(out.exists())

    def test_codex_stdout_fallback_with_explicit_sandbox(self) -> None:
        binary, trace_path = _shim(self.workdir, "codex", stdout=json.dumps(_OUTCOME))
        agent = CodexAgentAdapter("gpt-6.2-sol", self.workdir, binary, sandbox="danger-full-access")
        self.assertEqual(agent.implement(self.brief, self.stage), AgentOutcome(**_OUTCOME))
        trace, = _read_trace(trace_path)
        self.assertEqual(trace["args"][5:7], ["-s", "danger-full-access"])
        self.assertNotIn("--approve-for-me", trace["args"])
        self.assertFalse(Path(trace["args"][-4]).exists())

    def test_claude_response_envelopes(self) -> None:
        envelopes = [
            {"structured_output": _OUTCOME, "result": "ignored"},
            {"result": f"```json\n{json.dumps(_OUTCOME)}\n```"},
            _OUTCOME,
        ]
        for index, envelope in enumerate(envelopes):
            with self.subTest(envelope=envelope):
                binary, trace_path = _shim(self.workdir, f"claude-{index}", stdout=json.dumps(envelope))
                agent = ClaudeAgentAdapter("haiku", self.workdir, binary)
                self.assertEqual(agent.implement(self.brief, self.stage), AgentOutcome(**_OUTCOME))
                trace, = _read_trace(trace_path)
                self.assertEqual(trace["args"], [
                    "-p", "--model", "haiku", "--output-format", "json",
                    "--json-schema", trace["args"][6], "--permission-mode", "acceptEdits",
                ])
                self.assertEqual(trace["schema"], OUTCOME_JSON_SCHEMA)
                self.assertEqual(Path(trace["cwd"]), self.workdir)
                self.assert_prompt(trace["stdin"])

    def test_agy_stream_and_schema_cleanup(self) -> None:
        raw = json.dumps(_OUTCOME, ensure_ascii=False)
        events = [
            {"event": "result", "result": raw},
            {"event": "result", "structured_output": _OUTCOME},
            {"event": "assistant", "message": {"content": [{"type": "text", "text": raw}]}},
        ]
        for index, event in enumerate(events):
            with self.subTest(event=event):
                stdout = "\n".join(("diagnostic", json.dumps({"event": "start"}), json.dumps(event)))
                binary, trace_path = _shim(self.workdir, f"agy-{index}", stdout=stdout)
                agent = AgyAgentAdapter("gemini-4-neon-high", self.workdir, binary)
                self.assertEqual(agent.implement(self.brief + "長文" * 9000, self.stage), AgentOutcome(**_OUTCOME))
                trace, = _read_trace(trace_path)
                schema = Path(trace["args"][-1])
                self.assertEqual(trace["args"], [
                    "--input-format", "stream-json", "--output-format", "stream-json",
                    "--mode", "accept-edits", "--dangerously-skip-permissions",
                    "--model", "gemini-4-neon-high", "--json-schema", str(schema),
                ])
                self.assertEqual(trace["schema"], OUTCOME_JSON_SCHEMA)
                self.assertEqual(Path(trace["cwd"]), self.workdir)
                self.assertEqual(len(trace["stdin"].splitlines()), 1)
                self.assertTrue(trace["stdin"].endswith("\n"))
                envelope = json.loads(trace["stdin"])
                self.assertEqual(envelope["event"], "user")
                self.assert_prompt(envelope["message"]["content"])
                self.assertIn("長文" * 9000, envelope["message"]["content"])
                self.assertFalse(schema.exists())

    def test_agy_uses_final_valid_outcome_from_text_chunks(self) -> None:
        final = {**_OUTCOME, "blocked_question": None}
        raw = json.dumps(final, ensure_ascii=False)
        events = [
            {"event": "result", "structured_output": _OUTCOME},
            {"event": "assistant", "delta": {"text": raw[:30]}},
            {"event": "assistant", "delta": {"text": raw[30:]}},
            {"event": "result", "result": "invalid outcome"},
            {"event": "user", "message": {"content": json.dumps(_OUTCOME)}},
        ]
        binary, trace_path = _shim(self.workdir, "agy", stdout="\n".join(map(json.dumps, events)))
        agent = AgyAgentAdapter("custom-model", self.workdir, binary, skip_permissions=False)
        self.assertEqual(agent.implement(self.brief, self.stage), AgentOutcome(**final))
        self.assertNotIn("--dangerously-skip-permissions", _read_trace(trace_path)[0]["args"])

    def test_agent_temp_files_cleaned_after_failure(self) -> None:
        for adapter, schema_flag in ((CodexAgentAdapter, "--output-schema"), (AgyAgentAdapter, "--json-schema")):
            with self.subTest(adapter=adapter):
                binary, trace_path = _shim(self.workdir, adapter.provider, error=7)
                with self.assertRaisesRegex(AgentError, "exited 7: shim failure"):
                    adapter("test", self.workdir, binary).implement(self.brief, self.stage)
                trace, = _read_trace(trace_path)
                schema = Path(trace["args"][trace["args"].index(schema_flag) + 1])
                self.assertFalse(schema.exists())
                self.assertFalse(schema.parent.exists())

    def test_command_verifier(self) -> None:
        workspace = self.workdir / "stage-space"
        workspace.mkdir()
        (workspace / "marker").touch()
        check = [sys.executable, "-c", "from pathlib import Path; assert Path('marker').is_file()"]
        self.assertTrue(CommandVerifierAdapter(check, self.workdir).verify({}, str(workspace)).passed)
        self.assertTrue(CommandVerifierAdapter(check, workspace).verify({}, None).passed)
        self.assertTrue(CommandVerifierAdapter("echo verified", workspace).verify({}, None).passed)
        fail = [sys.executable, "-c", "import sys; print('x' * 1300); sys.stderr.write('failed'); sys.exit(7)"]
        verdict = CommandVerifierAdapter(fail, self.workdir).verify({}, None)
        self.assertFalse(verdict.passed)
        self.assertEqual(verdict.missing, ["検証コマンド失敗 (exit 7)"])
        self.assertEqual(verdict.feedback, ("x" * 1300 + "\nfailed")[-1200:])


class PlanCliTests(unittest.TestCase):
    def cli(self, *arguments: str, env: dict | None = None) -> dict:
        proc = subprocess.run([sys.executable, "-B", str(_EXAMPLE / "runner.py"), *arguments],
                              capture_output=True, encoding="utf-8", env=env, timeout=30)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        return json.loads(proc.stdout)

    def test_list_presets(self) -> None:
        result = self.cli("--list-presets")
        self.assertEqual(result["presets"], PRESETS)
        self.assertEqual(result["model_aliases"], MODEL_ALIASES)
        self.assertIn("Claude & GPT 枠", result["presets"]["agy"]["quota_note"])
        self.assertIn("Gemini Neon 枠", result["presets"]["agy"]["quota_note"])

    def test_agy_dry_run(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            home = Path(temp) / "missing-home"
            result = self.cli("--dry-run", "--plan", str(_EXAMPLE / "sample-plan.json"), "--preset", "agy",
                              "--verify-cmd", "python -c 'print(1)'", "--home", str(home),
                              "--binary", "nonexistent-ttjcore", env={**os.environ, "AGY_BIN": "nonexistent-agy"})
            self.assertFalse(home.exists())
        self.assertEqual(len(result["plan"]["stages"]), 2)
        self.assertEqual(result["agent"]["argv"], [
            "nonexistent-agy", "--input-format", "stream-json", "--output-format", "stream-json",
            "--mode", "accept-edits", "--dangerously-skip-permissions",
            "--model", "claude-sonnet-5-5-medium", "--json-schema", "<schema-file>",
        ])
        self.assertEqual(result["escalation"]["name"], "agy:gemini-4-neon-high")
        self.assertEqual(result["verifier"]["command"], "python -c 'print(1)'")
        self.assertTrue(result["verifier"]["shell"])

    def test_cross_provider_cli_overrides(self) -> None:
        args = ("--dry-run", "--plan", str(_EXAMPLE / "sample-plan.json"), "--preset", "claude",
                "--agent", "codex:luna", "--codex-sandbox", "workspace-write")
        result = self.cli(*args, "--escalation", "agy:neon")
        self.assertEqual(result["agent"]["name"], "codex:gpt-6-luna")
        self.assertEqual(result["escalation"]["name"], "agy:gemini-4-neon-high")
        self.assertIn("workspace-write", result["agent"]["argv"])
        self.assertNotIn("--approve-for-me", result["agent"]["argv"])
        self.assertIn("warning", result["verifier"])
        self.assertIsNone(self.cli(*args, "--no-escalation")["escalation"])


class AdapterIntegrationTests(RunnerTestBase):
    def test_codex_to_agy_against_real_core(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            workdir = Path(directory).resolve()
            weak = {**_OUTCOME, "blocked_question": None}
            strong = {**weak, "result": "上位モデルが修正"}
            codex, codex_trace = _shim(workdir, "codex", output_file=weak)
            agy, agy_trace = _shim(workdir, "agy", marker="verified",
                                   stdout=json.dumps({"event": "result", "structured_output": strong}))
            verifier = CommandVerifierAdapter([
                sys.executable, "-c",
                "from pathlib import Path; import sys; "
                "sys.exit(0 if Path('verified').exists() else 'marker missing')",
            ], workdir)
            runner = self.make_runner(CodexAgentAdapter("gpt-6-luna", workdir, codex), verifier,
                                      AgyAgentAdapter("gemini-4-neon-high", workdir, agy))
            summary = runner.run([StageSpec("記録を作成", ["マーカーが存在する"])])
            codex_calls = _read_trace(codex_trace)
            agy_call, = _read_trace(agy_trace)
        stage, = summary.stages
        self.assertTrue(summary.escalated)
        self.assertEqual(stage.status, "done")
        self.assertEqual(stage.agents_used, ["codex:gpt-6-luna", "codex:gpt-6-luna", "agy:gemini-4-neon-high"])
        self.assertEqual(len(codex_calls), 2)
        self.assertIn(stage.job, codex_calls[0]["stdin"])
        self.assertIn("marker missing", codex_calls[1]["stdin"])
        self.assertIn("marker missing", json.loads(agy_call["stdin"])["message"]["content"])
        self.assertEqual(summary.cli_retries, 0)
        self.assertEqual(summary.findings_reported, 1)
        self.assertEqual(summary.findings_duplicates_suppressed, 2)
        self.assertEqual(summary.artifacts, ["file:note.txt"])
        job = self.client.snapshot(stage.job)["job"]["record"]
        self.assertEqual(job["status"], "completed")
        self.assertEqual(job["result"], strong["result"])

    def test_sample_plan_cli_runs_all_stages(self) -> None:
        with tempfile.TemporaryDirectory(prefix="external-runner workdir ") as directory:
            workdir = Path(directory)
            script = workdir / "plan shim.py"
            script.write_text(
                "import json, sys\n"
                "from pathlib import Path\n"
                "stage = json.load(sys.stdin)['stage']\n"
                "Path('release-checklist.md').write_text(stage['title'], encoding='utf-8')\n"
                "print(json.dumps({'result': stage['title'], 'artifacts': ['file:release-checklist.md']}))\n",
                encoding="utf-8",
            )
            proc = subprocess.run([
                sys.executable, "-B", str(_EXAMPLE / "runner.py"), "--plan", str(_EXAMPLE / "sample-plan.json"),
                "--agent", f'cmd:"{sys.executable}" "plan shim.py"', "--no-escalation",
                "--workdir", str(workdir), "--home", self.home, "--binary", self.client.binary,
                "--verify-cmd", 'python -c "from pathlib import Path; assert Path(\'release-checklist.md\').is_file()"',
            ], capture_output=True, encoding="utf-8", timeout=60)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertTrue((workdir / "release-checklist.md").is_file())
        result = json.loads(proc.stdout)
        self.assertEqual([stage["status"] for stage in result["stages"]], ["done", "done"])
        self.assertEqual(result["cli_retries"], 0)


if __name__ == "__main__":
    unittest.main()
