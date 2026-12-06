# TTJCore

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/app-icon.png">
  <img src="assets/app-icon-light.png" alt="TTJ" width="96" height="96">
</picture>

[TTJ 2.0.0](https://github.com/northwest-systems/TTJ) に対応した Rust 製 CLI・ポートレス JSON-RPC バックエンドです。TCP ポートを開かず OS IPC（Windows Named Pipe / Linux・macOS Unix Domain Socket）で接続し、SQLite または PostgreSQL に状態・履歴・再送結果をトランザクション保存します。

## コンセプト

- **TTJ 2.0.0 準拠のデータ管理**：`Project` 配下に長期資産 3 本柱（`Knowledge` / `Artifact` / `Finding`）と `Task` を置き、`Task` 削除（`task.purge`）後も長期資産を保護します。
- **用途別の 3 ビュー分離**：作業再開用の軽量 `ticket.brief`、一覧監視用の `project.board`、規格交換用の `document.export` を目的に応じて使い分けます。
- **高水準 CLI と外部ランナーの分離**：Core 本体は状態管理・検証・イベント配信に専念し、`ttjcore work ...` CLI と差し替え可能な [外部ランナーサンプル](examples/external-runner/README.md) を分離しています。
- **外部監視の宣言と集約**：`Watch` 宣言と `Run.wait.watch` を Core 側で集約し、外部 Watcher や UI から一貫して参照できます。

## クイックスタート

Rust（Cargo）と C コンパイラ／リンカが必要です。

```sh
git clone https://github.com/northwest-systems/TTJCore.git
cd TTJCore
cargo install --path . --locked
ttjcore ensure
ttjcore call project.list
ttjcore work --help
ttjcore stop
```

- 複数環境を分ける場合は `--profile NAME` または `--home DIR` を指定します。
- TTJ 1.2.0 形式の DB を移行する場合は、旧 Core 停止後に `ttjcore migrate` を実行し、`ttjcore ensure` で再起動してください（新形式に合わない Worker / Knowledge ID は再採番されます）。

## ドキュメント

- **[TTJCore スキーマ・操作ガイド（HTML / GitHub Pages）](https://northwest-systems.github.io/TTJCore/schema-guide.html)**：12 オブジェクトのスキーマ・関係図・CLI / RPC 操作・外部ランナーとテスト方法（Pages の Source を GitHub Actions に設定すると [`.github/workflows/pages.yml`](.github/workflows/pages.yml) で自動公開されます）。
- **[TTJCore スキーマ・操作ガイド（HTML / htmlpreview で今すぐ閲覧）](https://htmlpreview.github.io/?https://github.com/northwest-systems/TTJCore/blob/main/docs/schema-guide.html)**（ソース：[docs/schema-guide.html](docs/schema-guide.html)）
- **[同梱 TTJ 2.0.0 仕様](docs/ttj-2.0.0/specification.md)** / **[JSON 参照形式](docs/ttj-2.0.0/json-format.md)** / **[ユースケース](docs/ttj-2.0.0/usecases/README.md)**
- **[TTJCore Skill](skills/ttjcore/SKILL.md)** / **[プロトコル仕様](skills/ttjcore/references/protocol.md)**
- **[外部ランナーサンプル](examples/external-runner/README.md)**
- **操作例**：[PowerShell 7](docs/usage-powershell.md) / [Bash](docs/usage-bash.md) / [進捗監視・通知](docs/progress-notifications.md)

## テスト

通常は SQLite のみで全テストを実行できます。

```sh
cargo test --locked
cargo build --locked
python -m unittest discover -s examples/external-runner
python examples/external-runner/runner.py --demo
```

PostgreSQL 互換テストを実行する場合はテスト専用 DB の URL を `TTJCORE_TEST_POSTGRES_URL` に設定し、`cargo test --locked -- --ignored` を実行します。

## ライセンス

[Apache-2.0](LICENSE)
