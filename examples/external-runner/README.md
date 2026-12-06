# TTJCore 外側ランナー（リファレンス実装）

TTJCore の **外側** で `work brief` 注入・`work done` 記録・独立検証ループを代行する、差し替え可能なサンプルです。
GYUMU や各チームの CI / オーケストレーターに置き換える前提で、最小構成（Python 3.10+ 標準ライブラリのみ、Windows / Linux 対応）で書かれています。

| ファイル | 内容 |
|---|---|
| `runner.py` | `TtjCoreClient` / 差し替え用インターフェース / `ExternalRunner` / `--demo` |
| `test_runner.py` | 実機 `ttjcore` を一時ホームで起動する `unittest` |

## 責務境界：なぜコアに入れず外側に置くのか

- TTJCore 本体は **状態・契約・イベントの永続コア**。プロセスを起動せず、モデルも呼ばない。
- LLM に `ttjcore` CLI を手打ちさせると、シェル往復と引数ミスのリトライでトークンが増える。
- そこで「どのモデルをどう呼ぶか」「何で検証するか」「何回で上位へ上げるか」という **運用ポリシー** は外側に出し、コアは契約と記録だけを担う。
  ポリシーは組織ごとに異なるため、コアに固定せず差し替え可能にしている。
- 実測（参考）：CLI リトライ 0 回、上位モデル消費 87.2% 削減。

| 層 | 担当 |
|---|---|
| TTJCore コア（`src/`） | Task/Ticket/Job・Finding・Watch の永続化、遷移検証、brief 生成、重複 Finding 抑止 |
| 外側ランナー（本サンプル） | CLI 呼び出し、brief 注入、モデル呼び出し、記録の代行、検証ループ、エスカレーション |

## 利用フロー

```mermaid
flowchart TD
    A["① 上位モデルが計画 (StageSpec 群)"] --> B["② ランナー: quick-start で起票 + work brief 注入"]
    B --> C["③ AgentAdapter: 担当モデルが実装に専念 (CLI 手打ち不要)"]
    C -->|blocked_question| X["work block --category ambiguity で安全停止 (推測続行しない)"]
    C --> D["④ ランナー: finding report 代行 (重複は Core が抑止)"]
    D --> E["⑤ VerifierAdapter: 独立検証"]
    E -->|PASS| F["work done --result --artifact を記録"]
    E -->|FAIL| G{"EscalationPolicy.should_escalate?"}
    G -->|No| H["フィードバック付きで差し戻し"] --> C
    G -->|Yes| I["上位モデルの AgentAdapter へ切替"] --> C
    E -->|"試行上限超過"| Y["work block --category defect で停止"]
```

> **補足（実装上の順序）**：`work done` は Job を終端状態にするため、本サンプルでは **独立検証 PASS 後に 1 回だけ** 記録します。
> `finding report` は実装直後（検証前）に代行記録します。

## 差し替えポイント

すべて `runner.py` の抽象基底クラスです。`ExternalRunner(client, agent, verifier, escalation_agent=..., policy=...)` に渡します。

### AgentAdapter（実装モデルの呼び出し方）

`implement(brief_text, stage_spec) -> AgentOutcome(result, artifacts, findings, blocked_question)`

```python
import subprocess
from runner import AgentAdapter, AgentOutcome, StageSpec

class CommandAgent(AgentAdapter):
    name = "implementation"
    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        p = subprocess.run(["my-agent", "--json"], input=brief_text,
                           capture_output=True, text=True, encoding="utf-8")
        data = parse_my_json(p.stdout)   # 自前でパース
        return AgentOutcome(result=data["summary"], artifacts=data["files"],
                            findings=data.get("out_of_scope", []),
                            blocked_question=data.get("question"))
```

任意の CLI を使うだけなら同梱の `SubprocessAgentAdapter(["my-agent", "--json"])` が使えます。
stdin に `{"brief","stage"}` を渡し、stdout の `{"result","artifacts","findings","blocked_question"}` を読みます。

`findings` の要素は `{"kind": "issue|proposal", "summary": "...", "paths": ["path"], "detail": "..."}` です。
`blocked_question` を返すと、ランナーは推測続行せず `work block --category ambiguity` で停止します。

### VerifierAdapter（独立検証）

`verify(work_summary, diff_or_workspace) -> VerifyOutcome(passed, missing, unauthorized, feedback)`

```python
import subprocess
from runner import VerifierAdapter, VerifyOutcome

class PytestVerifier(VerifierAdapter):
    def verify(self, work_summary, diff_or_workspace):
        p = subprocess.run(["python", "-m", "pytest", "-q"], cwd=diff_or_workspace,
                           capture_output=True, text=True)
        if p.returncode == 0:
            return VerifyOutcome(passed=True)
        return VerifyOutcome(passed=False, missing=["テスト失敗"], feedback=p.stdout[-800:])
```

FIDEL やレビューア用モデルも同じ形です。`missing` / `unauthorized` が空でなければ FAIL 扱いになります。
`StageSpec.workspace` が `diff_or_workspace` に渡ります。

### EscalationPolicy（差し戻し上限・上位切替条件）

```python
from runner import EscalationPolicy, ExternalRunner

class EscalateOnUnauthorized(EscalationPolicy):
    def should_escalate(self, attempt, verify_outcome):
        return bool(verify_outcome.unauthorized) or attempt >= 2
    def max_attempts(self):
        return 3

runner = ExternalRunner(client, CommandAgent(), PytestVerifier(),
                        escalation_agent=ReviewAgent(),   # 上位モデル
                        policy=EscalateOnUnauthorized())
summary = runner.run(plan)
```

既定の `ThresholdEscalationPolicy(escalate_after=2, total_attempts=4)` は、2 回連続 FAIL で上位へ切り替え、総試行 4 回で打ち切ります。
打ち切り時は `work block --category defect` で停止し、完了扱いにはしません。

## 実行サマリ

`runner.run(plan)` は `RunSummary`（CLI 成功/失敗回数、`cli_retries`（常に 0）、成果物、Finding 報告数・重複抑止数、`escalated`、ステージ別結果）を返します。

## 実行方法

```
cargo build --locked
python examples/external-runner/runner.py --demo
python -m unittest discover -s examples/external-runner -v
```

バイナリの場所は環境変数 `TTJCORE_BIN` でも指定できます（Linux は `target/debug/ttjcore`）。
テストとデモは一時ホームディレクトリで Core を起動し、終了時に停止・削除します。

The runner writes TTJ 2.0.0 records. On completion, `--artifact` registers Project Artifacts and stores their IDs in `Job.evidence`. Finding reports use `paths` and ordered `tickets`. The demo reports `cli_retries` as zero for both stages.
