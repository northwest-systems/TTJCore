"""外側ランナーの自動テスト（実機 ttjcore を一時ホームで起動して検証）。

実行:
    python -m unittest discover -s examples/external-runner -v
バイナリは環境変数 TTJCORE_BIN、未指定なら target/debug/ttjcore(.exe) を使う。
"""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from runner import (  # noqa: E402
    AgentOutcome, ExternalRunner, MockAgentAdapter, MockVerifierAdapter, StageSpec,
    SubprocessAgentAdapter, ThresholdEscalationPolicy, TtjCoreClient, VerifyOutcome,
    default_ttjcore_path,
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


if __name__ == "__main__":
    unittest.main()
