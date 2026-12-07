# TTJCore

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/app-icon.png">
  <img src="assets/app-icon-light.png" alt="TTJ" width="96" height="96">
</picture>

## 概要

[TTJ 2.0.0](https://github.com/northwest-systems/TTJ) に準拠した、Rust 製 CLI・ポートレス JSON-RPC バックエンドです（v0.3.1）。UI や外部ランナーとは独立して動作し、OS IPC（Windows Named Pipe / Linux・macOS Unix Domain Socket）経由で接続します。

- **永続化とトランザクション**：SQLite を標準とし、SeaORM を介して PostgreSQL へ切り替えられます。変更・履歴・再送結果を同一トランザクションで保存します。
- **長期資産と 3 ビュー分離**：`Project` 配下に `Knowledge`・`Artifact`・`Finding` を永続保管（`task.purge` 後も保護）し、作業再開用の `ticket.brief`・監視用の `project.board`・交換用の `document.export` を用途別に提供します。
- **高水準 CLI と外部監視**：`ttjcore work ...` サブコマンドに加え、`Watch` 宣言と `Run.wait.watch` の集約、表示アイコンカタログ（`icons.*`）を備えます。

## クイックスタート

ビルド環境には Rust stable の Cargo と OS の C compiler・linker が必要です。Cargo は Core と依存 crate をビルドし、次のコマンドで実行ファイルを Cargo の bin ディレクトリへインストールします。SQLite driver のビルドにも C compiler を使います。

```sh
git clone https://github.com/northwest-systems/TTJCore.git
cd TTJCore
cargo install --path . --locked
ttjcore ensure
ttjcore call project.list
ttjcore work --help
```

`ttjcore` を PATH から実行できる状態にしてください。`ensure` は標準 DB を初期化し、GUI なしで Core を常駐起動します。すでに起動中なら同じ Core に接続します。

作成 ID は Core が自動発行します。停止は `ttjcore stop` です。クライアントを閉じても Core は動作を続けます。

## コマンド操作の例

サンプル Project の作成・更新から作業完了までの操作例や、図解ガイド・外部ランナーのサンプルです。

- [TTJCore スキーマ・操作ガイド（HTML / GitHub Pages）](https://northwest-systems.github.io/TTJCore/schema-guide.html)（GitHub Pages の Source を GitHub Actions に設定すると [`.github/workflows/pages.yml`](.github/workflows/pages.yml) で自動公開されます）
- [TTJCore スキーマ・操作ガイド（HTML / htmlpreview で今すぐ閲覧）](https://htmlpreview.github.io/?https://github.com/northwest-systems/TTJCore/blob/main/docs/schema-guide.html)（ソース：[docs/schema-guide.html](docs/schema-guide.html)）
- [PowerShell 7](docs/usage-powershell.md)
- [Bash](docs/usage-bash.md)（JSON 処理に jq を使用）
- [Job の監視 CLI・端末通知](docs/progress-notifications.md)
- [外部ランナーサンプル](examples/external-runner/README.md)

## フォルダ構造

Linux の `tree` 形式で、配布対象のフォルダと末端ファイルを示します。`.git` とローカルの生成物は含みません。

```text
TTJCore/                            # Rust製CLI・Core
├── .github/                        # GitHubの設定
│   └── workflows/                  # GitHub Actions
│       ├── ci.yml                  # ビルド・テストのCI
│       └── pages.yml               # GitHub PagesへのHTMLドキュメント公開
├── assets/                         # 共通アイコン
│   ├── app-icon-black.png          # 単色・黒の透過PNG
│   ├── app-icon-light.png          # ライト用の透過PNG
│   ├── app-icon-white.png          # 単色・白の透過PNG
│   └── app-icon.png                # ダーク用の透過PNG
├── docs/                           # 規格全文・HTMLガイド・操作例
│   ├── index.html                  # GitHub Pages用ドキュメント一覧
│   ├── schema-guide.html           # TTJCoreスキーマ・操作ガイド（HTML）
│   ├── ttj-2.0.0/                  # TTJ 2.0.0規格本文・JSON参照形式・利用例・図解ガイド
│   ├── usage-powershell.md         # PowerShell 7の操作例
│   ├── usage-bash.md               # Bashの操作例
│   └── progress-notifications.md   # Jobの監視CLI・端末通知
├── examples/                       # 差し替え可能な周辺サンプル
│   └── external-runner/            # 外部ランナーリファレンス実装と結合テスト
├── skills/                         # LLM向け利用スキル
│   └── ttjcore/                    # Coreの利用スキル
│       ├── references/             # 仕様の参照資料
│       │   ├── ttj-2.0.0/          # 用途別に読むTTJ 2.0.0スキル
│       │   │   ├── SKILL.md
│       │   │   ├── LICENSE
│       │   │   └── references/     # 計画・状態・レビュー・文脈などの短い参照文書
│       │   └── protocol.md         # CLI・JSON-RPC・eventの仕様
│       └── SKILL.md                # LLM向けの操作手順（1ページ上限）
├── src/                            # Rustソース
│   ├── autostart.rs                # OSログオン時自動起動の登録・解除
│   ├── document.rs                 # TTJ 2.0.0の型・検証・ファイル分割
│   ├── engine.rs                   # TTJの規則・CRUD・status変更
│   ├── engine/
│   │   └── extensions.rs           # Artifact・Finding・Watch・Icons・3ビュー拡張
│   ├── entity.rs                   # SeaORMのtable定義
│   ├── ipc.rs                      # ローカルIPC・stdio bridge
│   ├── lib.rs                      # Coreのmodule公開
│   ├── main.rs                     # CLIの入口
│   ├── migration.rs                # DBスキーマ作成・1.2.0→2.0.0移行
│   ├── profile.rs                  # プロファイル解決・config.json読込
│   ├── progress.rs                 # Job状態の監視・OSC 7501出力
│   ├── rpc.rs                      # JSON-RPCの検証
│   ├── startup.rs                  # 標準DBの準備・常駐Coreの起動
│   ├── store.rs                    # ORM・transaction・変更通知
│   ├── store/
│   │   └── reads.rs                # インデックス利用の限定取得・ページネーション
│   └── work_cli.rs                 # 高水準 `ttjcore work` サブコマンド
├── tests/                          # 自動テスト
│   ├── contract.rs                 # SQLite・PostgreSQLの動作契約
│   ├── document.rs                 # TTJ 2.0.0の入出力・連番・待機循環
│   ├── guardrails.rs               # 300タスク性能・SKILLサイズ・Finding/Watch/Artifact検証
│   ├── ipc.rs                      # IPC経由の呼び出し
│   ├── lifecycle.rs                # Worker認可・作業継続・文脈分離
│   ├── purge.rs                    # Task物理削除・要約履歴・長期資産保護・容量回収
│   ├── startup.rs                  # Coreの自動起動・停止・DB移行
│   └── work_cli.rs                 # `ttjcore work` のヘルプ・引数案内
├── .gitignore                      # Gitの除外設定
├── Cargo.lock                      # 依存crateのバージョン固定
├── Cargo.toml                      # package情報・依存crate
├── compose.postgres-test.yaml      # PostgreSQL互換性テスト用DB
├── LICENSE                         # Apache-2.0ライセンス
└── README.md                       # 概要・クイックスタート・フォルダ構造
```

Cargo が取得する直接依存は次のとおりです。推移依存のバージョンは `Cargo.lock` に固定しています。

| crate | 用途 |
|---|---|
| sea-orm | SQLite・PostgreSQL 共通の DB 操作 |
| tokio | DB・IPC・変更通知の非同期実行 |
| interprocess | named pipe・Unix domain socket |
| serde・serde_json | JSON 入出力 |
| time | timezone 付き日時の検証・生成 |
| uuid | record ID・operation ID・接続用 token の生成 |
| base64 | OSC 7501 の日本語ラベル・メッセージの符号化 |
| percent-encoding | URL・接続文字列のエンコード |
| sha2 | Finding 重複照合キー・Icon ID のハッシュ生成 |
| windows-sys | Windows 自動起動登録（Windows のみ） |

## DBとprofile

標準 DB は Core profile 内の `core.sqlite` です。profile は Windows では `LOCALAPPDATA/.ttjcore`、Linux・macOS では `$HOME/.ttjcore` です。`TTJCORE_HOME`、または各 CLI コマンドの前の `--home <data-dir>` で変更できます。Unix では他ユーザーが書き込めない、socket の path 長制約に収まる短いディレクトリを使います。profile には接続用 token も保存されるため、Git へ保存したり共有したりしないでください。

```sh
ttjcore --home /path/to/profile ensure
ttjcore --home /path/to/profile call project.list
ttjcore --home /path/to/profile stop
```

インストール先で管理する場合は、実行ファイルと同じディレクトリの `profiles/<name>` を `--profile <name>` で選べます。名前には小文字の英数字・ハイフン・アンダースコアを使えます。設定と SQLite を書き込める、自分のアカウント用のインストール先を使ってください。

```text
ttjcore --profile work ensure
ttjcore --profile work call project.list
ttjcore --profile work stop
```

プロファイル内の `config.json` がある場合は、その設定を Core の起動時に使います。`{}` で標準の `core.sqlite` を使えます。`sqlite_file` でプロファイル内の別のファイル名を指定できます。PostgreSQL を使う場合は `sqlite_file` の代わりに `database_url` を指定し、プロファイルごとに接続する DB を用意してください。

Windows では、`config.json` を保存したプロファイルを `ttjcore --profile work autostart register` で現在のユーザーのログオン時に起動するよう登録できます。`ttjcore --profile work autostart unregister` でそのプロファイルの登録を解除します。今動いている Core を終了する操作は `ttjcore --profile work stop` です。実行ファイルやプロファイルを移動する場合は、移動前に登録を解除し、移動先で登録し直してください。

PowerShell 7:

```powershell
$env:TTJCORE_DATABASE_URL = 'postgresql://<role>:<password>@<host>:<port>/<database>'
ttjcore ensure
```

Bash:

```sh
export TTJCORE_DATABASE_URL='postgresql://<role>:<password>@<host>:<port>/<database>'
ttjcore ensure
```

password は URL encode し、認証・TLS 設定に応じた接続 option を指定します。接続情報を Git へ保存しないでください。稼働中の設定と起動時の設定に違いがあれば `ensure` がエラーを返します。変更を反映するには、選択したプロファイルを `stop` してから `ensure` してください。`init` は schema 作成、`serve` は foreground 起動に使えます。`serve` は Ctrl+C でも停止できます。

Core プロファイルへの接続認証で操作を受け付け、`actor` を履歴に記録します。Ticket・Job の実行操作には担当 Worker を指定します。詳細は [protocol](skills/ttjcore/references/protocol.md) を参照してください。

DB 設定は `ensure`・`init`・`serve` が使います。`call`・`rpc`・`work` と各 UI は同じ profile の Core に接続し、DB へ直接接続しません。

`ttjcore --home /path/to/profile migrate` は対象の Core を停止し、TTJ 1.2.0 形式の DB を 2.0.0 に移行します。既存の履歴、表示設定、レコードを変換して引き継ぎ、旧 1.1.0 由来の `session` レコードは `ttj_history` を残したまま `ttj_records` から除き、2.0.0 形式に合わない Worker / Knowledge ID は再採番します。CLI は移行の有無と停止前の起動状態を返します。実行後に Core を起動するには `ensure` を使います。移行や保守のあいだ `ensure` による自動起動を抑止したい場合は、プロファイル直下に `no-autostart` ファイルを置くか環境変数 `TTJCORE_NO_AUTOSTART=1` を設定してください（旧版バイナリからの自動起動を防ぐには、先にインストール先の `ttjcore` を新版へ置き換えてから `migrate` してください）。

## API・LLMからの利用

CLI・JSON-RPC・event の仕様は [protocol](skills/ttjcore/references/protocol.md)、LLM 向けの入口は [skills/ttjcore/SKILL.md](skills/ttjcore/SKILL.md) です。

[TTJ 2.0.0 規格本文](docs/ttj-2.0.0/specification.md)・[JSON 参照形式](docs/ttj-2.0.0/json-format.md)・[利用例](docs/ttj-2.0.0/usecases/README.md)・[TTJCore スキーマガイド（HTML）](docs/schema-guide.html) は `docs` に配置しています。スキル内には [短い入口と用途別の参照文書](skills/ttjcore/references/ttj-2.0.0/SKILL.md) とライセンスを同梱します。`skills/ttjcore` を参照資料ごとコピーすれば、通常の作業規則と Core の操作を必要な話題だけオフラインで確認できます。

## テスト

通常は SQLite だけで実行できます。

```sh
cargo test --locked
```

外部ランナーサンプルの結合テストは、Core バイナリをビルドしたうえで実行できます。

```sh
cargo build --locked
python -m unittest discover -s examples/external-runner
python examples/external-runner/runner.py --demo
```

PostgreSQL は任意の接続先への互換性テスト用です。付属の Compose 設定はテスト専用で、memory 上の一時 DB を起動します。PostgreSQL 18 の公式 image を Docker が取得します。DB ポートは既定で host の loopback 15432 にだけ公開します。

PowerShell 7:

```powershell
$env:TTJCORE_POSTGRES_PASSWORD = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(24)).ToLowerInvariant()
docker compose -f compose.postgres-test.yaml -p ttjcore-test up -d --wait
$env:TTJCORE_TEST_POSTGRES_URL = "postgresql://ttjcore_test:$($env:TTJCORE_POSTGRES_PASSWORD)@127.0.0.1:15432/ttjcore_test"
cargo test --locked -- --ignored
docker compose -f compose.postgres-test.yaml -p ttjcore-test down
```

別の PostgreSQL でテストする場合も `TTJCORE_TEST_POSTGRES_URL` で指定できます。テストは record を作成・更新・論理削除するため、専用のテスト DB を使ってください。`TTJCORE_DATABASE_URL` とは別の設定なので、通常利用の SQLite は切り替わりません。

## ライセンス

[Apache-2.0](LICENSE)。
