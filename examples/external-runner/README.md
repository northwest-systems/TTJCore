# TTJCore 外側ランナー

TTJCore の作業ブリーフをコーディングエージェントに渡し、独立検証を経て完了と成果物を記録するサンプルです。Python 3.10 以降の標準ライブラリで動作し、Windows と Unix に対応します。通常の実行には TTJCore と、選んだプリセットに対応する認証済みのエージェント CLI が必要です。

## 組み込みプリセット

| プリセット | 担当モデル | 上位モデル | 利用枠 |
|---|---|---|---|
| `codex`（既定） | `codex:luna` → `gpt-6-luna` | `codex:sol` → `gpt-6.2-sol` | Codex |
| `claude` | `claude:haiku` → `haiku` | `claude:opus` → `opus` | Claude Code |
| `agy` | `agy:sonnet` → `claude-sonnet-5-5-medium` | `agy:neon` → `gemini-4-neon-high` | 担当は Claude & GPT 枠、上位は Gemini Neon 枠 |

`agy:carbon` は `gemini-4-carbon-medium`、`agy:opus` は `claude-opus-5-5-high` を指定します。各プロバイダーのモデル名は `provider:モデル名` で直接指定できます。エージェントの実行ファイルを指定するには `CODEX_BIN`、`CLAUDE_BIN`、`AGY_BIN` を設定します。

## CLI の使い方

リポジトリ直下で実行します。TTJCore の既定バイナリは `target/debug/ttjcore`（Windows は `.exe`）です。手元にバイナリがある場合は `--binary` で指定できます。ソースから用意する場合は Rust ツールチェーンの Cargo で `cargo build --locked` を実行します。

```sh
python -B examples/external-runner/runner.py --list-presets
python -B examples/external-runner/runner.py --plan examples/external-runner/sample-plan.json --preset agy --dry-run
```

`--dry-run` は JSON で計画、アダプターの引数配列、検証コマンドを表示します。`<schema-file>` と `<out-file>` には実行時に一時ファイルのパスが入ります。プレビューでは TTJCore とエージェント CLI の起動を省略します。

以下の例では各試行後に `release-checklist.md` の存在を確認します。実際の計画では、完了条件に合うコマンドに置き換えてください。

```sh
python -B examples/external-runner/runner.py --plan examples/external-runner/sample-plan.json --preset codex --verify-cmd "python -c \"from pathlib import Path; assert Path('release-checklist.md').is_file()\""
python -B examples/external-runner/runner.py --plan examples/external-runner/sample-plan.json --preset claude --verify-cmd "python -c \"from pathlib import Path; assert Path('release-checklist.md').is_file()\""
python -B examples/external-runner/runner.py --plan examples/external-runner/sample-plan.json --preset agy --verify-cmd "python -c \"from pathlib import Path; assert Path('release-checklist.md').is_file()\""
python -B examples/external-runner/runner.py --plan examples/external-runner/sample-plan.json --agent codex:luna --escalation agy:neon --verify-cmd "python -c \"from pathlib import Path; assert Path('release-checklist.md').is_file()\""
```

PowerShell では上の検証コマンドを `--verify-cmd 'python -c "from pathlib import Path; assert Path(''release-checklist.md'').is_file()"'` と指定できます。検証にシェルが不要なら、Python API の `CommandVerifierAdapter` に引数の配列を渡せます。

- `--agent` と `--escalation` はプリセットの各モデルを上書きします。`--no-escalation` は上位への切替を無効にします。既定では `--escalate-after 2` 回の検証失敗で切り替え、`--max-attempts 4` 回で打ち切ります。
- `--workdir` はエージェントの作業ディレクトリです。既定はカレントディレクトリです。`--home` は TTJCore のプロファイルを指定します。省略時は通常の設定を使います。
- `--verify-cmd` はシェルで実行します。終了コード 0 で合格となり、それ以外では出力の末尾を差し戻しに使います。省略時は警告を表示し、独立検証を省略します。
- Codex は既定で `--approve-for-me` を使います。`--codex-sandbox workspace-write` のように指定すると、指定したサンドボックスで実行します。Claude の既定は `acceptEdits` です。agy の既定では `--dangerously-skip-permissions` が渡され、権限確認を省略します。

## 計画ファイル

[sample-plan.json](sample-plan.json) をコピーし、UTF-8 の JSON として編集します。例ではチェックリストの作成と切り戻し手順の追記を順に行います。

| フィールド | 内容 |
|---|---|
| `project`、`worker`、`actor` | TTJCore のプロジェクト、ワーカー、操作主体の ID |
| `stages` | 実行順に並べたステージの配列 |
| `title`、`criteria` | 各ステージの件名と完了条件（文字列の配列） |
| `exclusions`、`permissions` | 作業対象外と許可事項（省略可能、文字列の配列） |
| `noask` | TTJCore に渡す真偽値（既定は `false`） |
| `workspace` | ステージの検証コマンドを実行するディレクトリ（省略可能、相対パスは `--workdir` 基準） |

ランナーは作業範囲外の発見を Finding として記録し、TTJCore が重複を抑止します。エージェントが `blocked_question` を返すと、該当の Job を `ambiguity` で停止します。検証合格後に `work done` で結果と成果物を記録します。試行上限までに合格できなければ `defect` で停止します。

## Python で差し替える

`runner.py` のインターフェースを実装し、`ExternalRunner(client, agent, verifier, escalation_agent=upper, policy=policy)` に渡します。`runner.run(stages)` はステージごとの状態、使用モデル、成果物、Finding 件数、TTJCore CLI の実行回数を含む `RunSummary` を返します。

- `AgentAdapter.implement(brief_text, stage_spec)` は `AgentOutcome(result, artifacts, findings, blocked_question)` を返します。Finding は `kind`（`issue` または `proposal`）、`summary`、`paths`、任意の `detail` を持ちます。任意の CLI を使う場合は `SubprocessAgentAdapter(["my-agent", "--json"])` または `--agent "cmd:my-agent --json"` を使えます。stdin は `brief` と `stage` を含む JSON、stdout は結果の JSON です。
- `VerifierAdapter.verify(work_summary, diff_or_workspace)` は `VerifyOutcome(passed, missing, unauthorized, feedback)` を返します。独立レビューやテスト結果を使えます。`missing` または `unauthorized` があれば差し戻します。
- `EscalationPolicy.should_escalate(attempt, verify_outcome)` と `max_attempts()` で、上位への切替条件と総試行回数を指定します。

## デモとテスト

```sh
python -B examples/external-runner/runner.py --demo
python -B -m unittest discover -s examples/external-runner -v
```

デモと結合テストは一時プロファイルで実際の TTJCore を起動し、終了時に停止します。テスト用のバイナリは `TTJCORE_BIN` で指定できます。エージェント CLI のテストは Python の代替プロセスを使うため、エージェントのインストールや認証は不要です。
