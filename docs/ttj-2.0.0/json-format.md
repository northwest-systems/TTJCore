# TTJ JSON参照形式 v2.0.0

- [定義] 以下は項目ごとの記入方法と例であり、ラベルはその行だけに適用する。各オブジェクトの図解は [オブジェクト図解ガイド](objects-guide.html) を参照する。
- [必須] 作業規則は [規格本文](specification.md) に従う。
- [必須] **配列と単一オブジェクトの原則、単一語フィールド、およびルートスキーマ構造（`project` 配下とルート `tickets[].jobs[].runs[]` の分離スキーマ）**：0〜複数があり得る項目（`workers`, `knowledges`, `tasks`, `artifacts`, `findings`, `tickets`, `jobs`, `runs` 等）のみ配列（空配列 `[]`・1件・複数件すべて許容、空配列時は記載省略可）とし、1つだけに定まっている項目（ルートの `project`、`Ticket.handoff`、`Run.wait`）は配列にせず単一オブジェクトとする。すべてのフィールド名は単一語（例：`task`・`worker`・`reason`・`updated`・`prev`・`evidence`）に統一し、すべての TTJ JSON 文書は以下の単一ルートスキーマに従う。ルート直下に `tasks`・`jobs`・`runs`・`handoff`・`knowledges`・`artifacts`・`findings` を直接配置する抜粋フラット形式、ルートの `project` を配列にする構造、`Task` の内側に `tickets` や `handoff` をネストする構造、または `Ticket.jobs` を ID 文字列配列にして `Job` 実体を外に出す二重管理は行わない。
  - [必須] **Root オブジェクトのキー（以下の4つのみ。配列はいずれも空配列時は記載省略可、単一オブジェクト `project` も未記載時は省略可）**：
    - `protocol`: `"TTJ/2.0.0"`（必須）
    - `workers`: `array<Worker>`（0〜複数あり得るため配列、空配列時は省略可）
    - `project`: `Project`（1つに定まっているため単一オブジェクト。Ticket 分割ファイル等で記載しない場合は省略可。内部に `id`, `name`, `knowledges[]`, `tasks[]`, `artifacts[]`, `findings[]` を持ち、`Task` の中に `tickets` や `handoff` は持たない）
    - `tickets`: `array<Ticket>`（0〜複数あり得るため配列、空配列時は省略可。各 `Ticket` は親 Task を指す `task` を必須とし、内部に `handoff` と `jobs[].runs[]` を持つ）
  - [必須] **階層の責務と逆参照の整理**：Project / Task 階層および長期資産3本柱（`Knowledge`・`Artifact`・`Finding`）は単一オブジェクト `project` 配下の `project.knowledges[]`・`project.tasks[]`・`project.artifacts[]`・`project.findings[]` で構成し、親要素の内側に置かれる `Task.project` 等の逆参照や `Task` 内の `tickets`・`jobs`・`handoff` は持たない。Ticket 以下の作業階層はルート直下の `tickets[].jobs[].runs[]` に分離し、各 `Ticket` が必ず `task`（`tsk-*`）で親 Task を、`worker`（`wkr-*`）で担当 Worker を参照する（`Job` や `Run`、`Handoff` は親の内側に置かれるため親への逆参照を持たない）。
- [必須] **省略規則と単一スキーマでのファイル分割**：すべての配列フィールドは、空配列 `[]`・1要素 `[ {...} ]`・複数要素 `[ {...}, {...} ]` のいずれも許容し、空配列 `[]` の場合はそのフィールドの記載自体を省略できる（省略時は空配列 `[]` として扱う）。また、単一オブジェクトの `project` も Ticket 分割ファイル等で記載しない場合は省略できる。この規則により、**100% 同一のルート JSON スキーマ** のまま、チケット単位で別ファイルに分けて排他操作する運用と1ファイルにまとめる運用の双方を扱える。
  - [定義] **Task 側のファイル（Project / Task / 長期資産管理ファイル）**：`protocol` と単一オブジェクト `project`（必要に応じて `workers`）のみを記載し、`tickets` は空配列として省略するため、`tickets` や `jobs` の記載は一切不要となる。
  - [定義] **Ticket 側のファイル（チケット単位の分割ファイル）**：`protocol` と `tickets`（内部に `jobs[].runs[]` や受け取る `handoff`）のみを記載し、`project`, `workers` は省略する。各 Ticket は `task` で親 Task に紐づく。
  - [定義] **1ファイルにまとめる場合**：同じルートオブジェクト内に単一オブジェクト `project` と配列 `tickets`（および必要に応じて `workers`）を両方記載する。
- [定義] `protocol` の値は規格名と版を1項目で識別し、同じ文書内の子レコードへの転記は不要。
- [必須] Project（`pj-`）・Task（`tsk-`）・Ticket（`tkt-`）・Job（`job-`）・Run（`run-`）・Knowledge（`knw-`）・Artifact（`art-`）・Finding（`fnd-`）は各接頭辞と英数字6桁または8桁の系列、1始まりの正の連番を使う（`<接頭辞><英数字6桁または8桁>-<1, 2, 3...>`）。新規 Worker は `wkr-<固有の英数字9桁>` とする。Handoff は ID を持たない。
- [例] ID・名称・時刻・URI・パス・成果物参照はすべて架空の値。
- [必須] Task・Ticket・Job・Artifact は空でない題名 `title` を持つ。Task・Job の目的と完了条件は `criteria` で示し、Ticket は配下 Job で作業計画と終了を扱う。
- [定義] `criteria` は Task・Job の完了を確認する条件の一覧。各条件は確認対象と合格になる状態が分かり、同じ証拠から一意に判定できる形で書く。
- [例] 「公開案内の『開催日時』欄に 6月15日 14:00 と表示される」。公開画面を目視して照合できる。
- [定義] Task・Ticket・Job の `status` は `todo`・`doing`・`waiting`・`paused`・`blocked`・`completed`・`canceled` の7値。
- [必須] 新規作成時の作業状態は、未指定でも `todo`。
- [必須] Ticket または Job を `status: "blocked"` にする場合は、停止分類 `block`（`ambiguity`・`defect`・`dependency`・`external` の4値）で理由を分類する。
- [必須] 更新で省略した項目は既存値を維持し、空にする場合は明示する。

## 1. Worker（`workers[]` の要素）

- [必須] `id: string`：Worker を一意に識別する不変の自動採番 ID（`wkr-<固有の英数字9桁>` 形式。末尾の連番は持たない）。
- [必須] `name: string`：変更可能な表示名。
- [禁止] 人間・自動化ツール・サービス等の種別分類を必須項目として追加する。
- [定義] 認証情報や実行環境設定は外部環境側で管理する。

```json
{
  "protocol": "TTJ/2.0.0",
  "workers": [
    {
      "id": "wkr-01234abcd",
      "name": "Alpha"
    }
  ]
}
```

## 2. Project（ルート単一オブジェクト `project`）

- [必須] `id: string`：Project を一意に参照する自動採番 ID（`pj-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `name: string`：何の領域か分かる名前（ID は自動採番とし、人間が判別しやすい名称は `name` に記載する）。
- [任意] `knowledges: array<Knowledge>`：長期知識の配列（空配列時は省略可）。Task が完了・削除されても Project 配下に永続保管する。
- [任意] `tasks: array<Task>`：Project に属する Task の配列（空配列時は省略可）。
- [任意] `artifacts: array<Artifact>`：成果物・確認証拠台帳の配列（空配列時は省略可）。Task が完了・削除されても Project 配下に永続保管する。
- [任意] `findings: array<Finding>`：作業中に見つけた別件課題・改善提案の配列（空配列時は省略可）。Task が完了・削除されても Project 配下に永続保管する。
- [任意] リポジトリ等の追加情報は必要な場合だけ保持する。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営"
  }
}
```

## 3. Task（`project.tasks[]` の要素）

- [必須] `id: string`：Task の自動採番 ID（`tsk-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `title: string`：Task を識別する空でない題名。成果の合否は `criteria` で判定する。
- [必須] `criteria: array<string>`：Task 全体の完了を、証拠から一意に判定できる条件を1件以上書く。
- [任意] `knowledges: array<string>`：同じ Project の Knowledge ID（`knw-*`）の保管用参照。管理・履歴調査用で、配下 Ticket の作業文脈には継承しない。
- [任意] `status: string`：作業状態（`todo`・`doing`・`waiting`・`paused`・`blocked`・`completed`・`canceled`。新規作成時の未指定は `todo`）。Run を持たない Task の計画内待機にも `waiting` を用いる。
- [任意] `deadline: string`：期限がある Task だけに完了期限（タイムゾーン付き ISO 8601）を書く。省略時は期限未設定として扱い、期限を過ぎてもそれだけで作業状態は変更しない。
- [任意] `artifacts: array<string>`：正式な納品物を示す、同じ Project の Artifact ID（`art-*`）配列（空配列時は省略可）。`Artifact` 実体は `project.artifacts[]` に保管し、`Task` には ID のみ記載する。
- [定義] `tickets` はルート直下の `tickets[]` に分離され、一時引き継ぎメモは受け取る側の `Ticket.handoff` に置かれるため、`Task` オブジェクト内には `tickets`・`jobs`・`handoff` を持たない。また、`Task` は `Project.tasks[]` の内側に配置されるため、逆参照フィールドも持たない。
- [禁止] `Task` 内に `tickets`・`jobs`・`handoff`・再開メモを持たせる、または期限を Ticket・Job へ重複記入させる。
- [定義] 修正・再実行により Ticket が増えても、同一 Task（同じ `task` ID）に紐づけて管理する。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "artifacts": [
      {
        "id": "art-9a8b7c6d-1",
        "title": "勉強会公開案内",
        "kind": "file",
        "uri": "docs/invitation.md",
        "summary": "日時・会場・申込方法を確定した案内文",
        "task": "tsk-e5f6a7b8-1",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "勉強会の案内を用意する",
        "criteria": [
          "日時・会場・申込方法が正しい案内文が確定している"
        ],
        "status": "completed",
        "deadline": "2026-01-08T18:00:00+09:00",
        "artifacts": [
          "art-9a8b7c6d-1"
        ]
      }
    ]
  }
}
```

## 4. Ticket（ルート `tickets[]` の要素）とファイル分割サンプル

- [必須] `id: string`：Ticket の自動採番 ID（`tkt-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `task: string`：所属する親 Task の ID（`tsk-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `worker: string`：担当する単一の `Worker.id`（`wkr-*`）。確定後の変更は禁止。
- [必須] `title: string`：作業を識別する空でない題名。
- [任意] `status: string`：作業状態（`todo`・`doing`・`waiting`・`paused`・`blocked`・`completed`・`canceled`。新規作成時の未指定は `todo`）。
- [必須] `block: string`（条件付き必須）：`status` が `"blocked"` のときの停止分類（`ambiguity`・`defect`・`dependency`・`external` の4値。非 `blocked` 時は省略可）。
  - `ambiguity`：仕様・要件・指示の曖昧さによる確認待ち。
  - `defect`：不具合・障害・回数や資源の上限到達による停止。
  - `dependency`：前提作業や他担当の成果待ち（`depends` と併用する場合を含む）。
  - `external`：外部環境・外部承認・権限不足等の外部要因による停止。
- [任意] `paths: array<string>`：その Ticket で対象とするファイルやディレクトリのパス一覧（空配列時は省略可）。
- [任意] `permissions: array<string>`：その Ticket 内で実行を許可する操作範囲の一覧（空配列時は省略可）。
- [任意] `noask: boolean`：許可範囲内で通常の事前確認を省略して進行してよいかを示す真偽値（未指定時は `false`）。
- [任意] `exclusions: array<string>`：その Ticket でやらないこと・除外事項（空配列時は省略可）。認識すり合わせ精度を上げるために記載する（`Job` には置かない）。
- [任意] `depends: array<string>`：実行依存（先に `completed` になる必要がある前提 Ticket の ID `tkt-*` の配列、空配列時は省略可）。循環依存は禁止。
- [任意] `refs: array<Ref>`：情報共有用の参照オブジェクト配列（実行依存 `depends` とは明確に区別する。空配列時は省略可）。各要素は `ticket: string`（必須、`tkt-*`）・`kind: string`（任意）・`note: string`（任意）を持つ。
- [任意] `knowledges: array<string>`：同じ Project に保管された Knowledge の ID（`knw-*`）参照。この配列が参照する `active` の版の本文を、読み出し時の作業文脈に含める。
- [任意] `result: string`：Ticket 全体の結果要約や判定メモ。
- [必須] `reason: string`（条件付き必須）：Ticket を `status: "canceled"` にする場合は中止理由の記録を必須とする（非 `canceled` 時は省略可）。
- [任意] `handoff: Handoff`：この Ticket が受け取る一時的な引き継ぎメモ（ID なしの単一オブジェクト `{ content?, updated? }`）。受け取り側が参照したら役割を終える揮発情報として扱う。
- [任意] `appended: boolean`：作成確定後に例外的な Job 追加を実施済みかどうかを示す真偽値（未指定時は `false`）。
- [必須] `jobs: array<Job>`：`Job` 実体を実行順に格納し、各 Job に `runs` を内包する（1件以上のチェック項目を保持する）。原則として確定後は Job 列を固定する。
- [禁止] 複数担当、Job ごとの個別担当、確定後の `worker` 変更、Ticket 独自の `criteria`、`Task` 内への `tickets` ネスト、および `Ticket.jobs` を ID 文字列配列にする実体分離。
- [必須] Ticket と既定の Job の定義は正式作成時に一括確定する。

Ticket・Job の作業文脈は、読み出し時に組み立てる `context`（文字列配列）。`Ticket.knowledges[]` が指す `active` な Knowledge の本文と、関係する `Ticket.handoff` の内容を一つの配列にまとめる。保存時は引き続き `Project.knowledges[]` と `Ticket.handoff` を使う。

### 4.1. ファイル分割する場合のサンプル（Task 側ファイルと Ticket 側ファイルの分離）

チケット単位で別ファイルに分けて複数 Worker が排他操作できるようにする場合、省略規則により、**100% 同一のルート JSON スキーマ** のまま以下のように Task 側のファイルと Ticket 側のファイルに分割する。

- [例] **Task 側のファイル（`project.tasks[]` のみで `tickets` / `jobs` の記載なし）**：`protocol` と単一オブジェクト `project`（必要に応じて `workers`）のみを記載し、ルート `tickets` は空配列として省略する。

```json
{
  "protocol": "TTJ/2.0.0",
  "workers": [
    {
      "id": "wkr-01234abcd",
      "name": "Alpha"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "勉強会の案内を用意する",
        "criteria": [
          "日時・会場・申込方法が正しい案内文が確定している"
        ],
        "status": "todo",
        "deadline": "2026-01-08T18:00:00+09:00"
      }
    ]
  }
}
```

- [例] **Ticket 側のファイル（`tickets[].jobs[].runs[]` のみで `task` 付き）**：`protocol` とルート `tickets` のみを記載し、`project`, `workers` は省略する。Ticket は `task`（`"tsk-e5f6a7b8-1"`）で親 Task に紐づく（未実行 Job の `runs` は空配列のため省略）。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文の初稿を作成し確認準備を整える",
      "paths": [
        "drafts/invitation-v1.md"
      ],
      "permissions": [
        "drafts/ 配下の新規作成と更新"
      ],
      "noask": true,
      "exclusions": [
        "参加者への案内メールの本送信は行わない",
        "申込フォームの外部公開設定は変更しない"
      ],
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "必要事項を揃えた案内文を作る",
          "criteria": [
            "日時・会場・申込方法が記載された案内文ドラフトが保存されている"
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "title": "案内文のリンクと開催日時を点検する",
          "criteria": [
            "リンク切れがなく開催要領と日時が一致している"
          ]
        }
      ]
    }
  ]
}
```

### 4.2. 1ファイルにまとめる場合のサンプル（`project` と `tickets` を両方記載）

- [例] 1つのファイルにまとめる場合もまったく同じルートスキーマに従い、同じルートオブジェクト内に単一オブジェクト `project`（`project.tasks[]`）と配列 `tickets`（`tickets[].jobs[].runs[]`）を両方記載する。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "勉強会の案内を用意する",
        "criteria": [
          "日時・会場・申込方法が正しい案内文が確定している"
        ]
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文の初稿を作成し確認準備を整える",
      "exclusions": [
        "参加者への案内メールの本送信は行わない",
        "申込フォームの外部公開設定は変更しない"
      ],
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "必要事項を揃えた案内文を作る",
          "criteria": [
            "日時・会場・申込方法が記載された案内文ドラフトが保存されている"
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "title": "案内文のリンクと開催日時を点検する",
          "criteria": [
            "リンク切れがなく開催要領と日時が一致している"
          ]
        }
      ]
    }
  ]
}
```

## 5. Job と status / result 分離（`tickets[].jobs[]` の要素）

- [必須] `id: string`：Job の自動採番 ID（`job-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `title: string`：作業を識別する空でない題名。
- [必須] `criteria: array<string>`：Job の完了可否を、証拠から一意に判定できる条件を1件以上書く。
- [任意] `paths: array<string>`：この Job で主に扱う対象パスの一覧（空配列時は省略可）。
- [任意] `instructions: string`：実行手順や補足指示が必要な場合に補う。
- [任意] `status: string`：進行状態（`todo`・`doing`・`waiting`・`paused`・`blocked`・`completed`・`canceled`。未指定時は `todo`）。
- [必須] `block: string`（条件付き必須）：`status` が `"blocked"` のときの停止分類（`ambiguity`・`defect`・`dependency`・`external` の4値。非 `blocked` 時は省略可）。
- [任意] `result: string`：`status` と分離された確認結果・業務判定・要約（例：`passed`・`approved`・`changes_requested`・`failed`・`interrupted`・`error` 等）。
- [任意] `resume: string`：中断・停止からの再開位置や、永続正本（`Run.wait`・管理履歴）だけでは一意に分からない再開・解除条件を1文で記載する（揮発性 `handoff` への記載を理由に省略しない）。
- [任意] `evidence: array<string>`：確認証拠を示す同じ Project の Artifact ID（`art-*`）配列（空配列時は省略可）。`Job` は証拠ファイルや URL の実体を直接所有せず、`Project.artifacts[]` の `art-*` ID のみを参照する。
- [任意] `runs: array<Run>`：実行試行（`Run`）オブジェクトの配列（未実行等の空配列時は `[]` または記載省略）。`Run` を `Job` の外に出さない。
- [定義] 親 Ticket と実行順序は `Ticket.jobs` 内の位置から分かるため、親 ID や順序番号、実行強制フラグは追加しない。
- [禁止] Job ごとの個別担当、複雑な分岐・子 Job・待機制御詳細、独立 `Request` オブジェクト、種別分類を追加する。
- [例] 次は作成時の通常 Job（未実行のため `runs` は省略、Ticket ファイル形式で表記）。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文の初稿を作成する",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "必要事項を揃えた案内文を作る",
          "paths": [
            "drafts/invitation-v1.md"
          ],
          "instructions": "前回の開催要領と最新の会場情報を照合して下書きを作成する。",
          "criteria": [
            "日時・会場・申込方法が記載された案内文ドラフトが保存されている"
          ]
        }
      ]
    }
  ]
}
```

- [例] 次はテスト実行 Job が実行自体を完了し、テスト結果として失敗を記録し、確認証拠の Artifact ID を `evidence` に記録した例（1ファイル形式で Artifact 実体も併記）。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "artifacts": [
      {
        "id": "art-9a8b7c6d-2",
        "title": "公開前検証ログ",
        "kind": "report",
        "uri": "logs/release-checks-01.log",
        "summary": "公開前検証コマンドの全実行ログと失敗箇所の記録",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-4",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "勉強会の案内を用意する",
        "criteria": [
          "日時・会場・申込方法が正しい案内文が確定している"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-6",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内ページの公開前検証を実施する",
      "status": "completed",
      "result": "failed",
      "jobs": [
        {
          "id": "job-1a2b3c4d-4",
          "title": "公開前検証を実行し結果を記録する",
          "criteria": [
            "全検証コマンドの実行ログと合否判定が保存されている"
          ],
          "status": "completed",
          "result": "failed",
          "evidence": [
            "art-9a8b7c6d-2"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-4",
              "started": "2026-01-01T02:20:00Z",
              "ended": "2026-01-01T02:25:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```

## 6. 終了判定・中止と新 Ticket による再実行

- [必須] Job は確認可能な証拠に基づき `criteria` をすべて満たしたら `completed`、中止を判断したら `canceled` にする。Job を単独で `canceled` にする場合は、実行中 Run があれば同時に終了（`result: "canceled"` 等を記録して閉鎖）し、停止要求を発行する。
- [必須] 後続 Job を開始するには、先行 Job がすべて `completed` または `canceled` であることに加え、[規格本文](specification.md) の開始条件をすべて満たす必要がある：前提 Ticket が `completed`、対象 Ticket および現在 Job が `todo` または `doing`（`paused`・`blocked`・`waiting`・終端でないこと）、親 Task（`Ticket.task` が指す Task）が `paused`・終端でないこと（親 Task が別 Ticket 起因で `waiting`・`blocked` であっても独立した実行可能 Ticket・Job は開始できる）、対象 Ticket の `worker` の一致、および先行 Job に対する停止確認または安全条件の確認。
- [必須] Ticket は全 Job が `completed` または `canceled` になれば `completed` にする。
- [必須] Ticket 自身がキャンセル済みなら `canceled` を維持し、中止理由（`reason`）を必須保持する。
- [定義] 次 Ticket が未作成でも、終了済み Ticket はアーカイブ・折りたたみできる。
- [例] 次は複合スクリプトの異常終了により Ticket を `canceled` にし、中止理由を `reason` に記録した例。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-4",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "ステージング環境へ案内ページを反映する",
      "status": "canceled",
      "reason": "ステージング反映スクリプトがタイムアウトし環境整合を確認できなかったため中止。復旧確認後に新Ticketで再実行する。",
      "jobs": [
        {
          "id": "job-1a2b3c4d-5",
          "title": "ステージング用アセットをビルドする",
          "criteria": [
            "ビルド成果物が生成されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-5e6f7a8b-5",
              "started": "2026-01-01T00:50:00Z",
              "ended": "2026-01-01T00:59:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-1a2b3c4d-6",
          "title": "ステージング環境へ反映スクリプトを実行する",
          "criteria": [
            "ステージング環境への反映と疎通確認が完了している"
          ],
          "status": "canceled",
          "result": "error",
          "evidence": [
            "art-9a8b7c6d-3"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-2",
              "started": "2026-01-01T01:00:00Z",
              "ended": "2026-01-01T02:00:00Z",
              "result": "error"
            }
          ]
        }
      ]
    }
  ]
}
```

## 7. 実行依存（`depends`）・情報共有参照（`refs`）・停止分類（`block`）

- [任意] `depends: array<string>` に、先に `completed` になる必要がある前提 Ticket の ID（`tkt-*`）を指定する（空配列時は省略可）。
- [必須] `depends` に循環依存・自己依存・重複参照を含めない（表示状態が `waiting`・`paused`・`blocked` 等のいずれであっても、非終端 Ticket・Job が保持する未解決 `Run.wait` と混在する循環も禁止。解消済み・解除済みの `Run.wait` は履歴として残しつつ依存グラフの辺からは除外する）。
- [任意] `refs: array<Ref>` に、前 Ticket の成果物・結果・中止理由、派生元・修正対象・再実行元などを情報共有専用として記録する（空配列時は省略可）。
- [必須] `refs` の各要素は参照先 `ticket: string`（`tkt-*`）を必須とし、任意で `kind: string`（例：`derived_from`・`fixes`・`rerun_of`・`related`）と `note: string` を付けられる。
- [禁止] `refs` を実行依存や状態遷移のゲート条件として扱う。
- [必須] Ticket または Job が `status: "blocked"` のときは `block`（`ambiguity`・`defect`・`dependency`・`external`）を設定する。再開位置や再開条件は `Job.resume` に記載する（揮発性 `Ticket.handoff` のみに再開条件を残すことは禁止）。
- [例] 次は前提 Ticket への情報参照（`refs`）を持ちつつ、外部要因で `blocked` になり、`block` と `Job.resume` を記録した例。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-5",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "会場使用許可を反映して案内文を確定する",
      "status": "blocked",
      "block": "external",
      "refs": [
        {
          "ticket": "tkt-c9d0e1f2-1",
          "kind": "related",
          "note": "案内文ドラフトの構成と開催日時表記を引き継ぐ"
        }
      ],
      "jobs": [
        {
          "id": "job-1a2b3c4d-7",
          "title": "会場使用許可番号を案内文に追記して確定する",
          "criteria": [
            "会場管理者発行の使用許可番号が案内文に正しく記載されている"
          ],
          "status": "blocked",
          "block": "external",
          "resume": "会場管理者から使用許可番号の正式回答を受け取り、案内文の会場欄へ追記する位置から再開する"
        }
      ]
    }
  ]
}
```

## 8. Run（`tickets[].jobs[].runs[]` の要素）

- [定義] `Run` は Job に属する実行試行を任意で記録する正本。コマンド実行かどうかにかかわらず同じ形式で記録する。各 `Job` オブジェクトの内部フィールド `runs`（未実行等の空配列時は `[]` または記載省略）として保持し、実行中であれば `result`（および `ended`）がまだ無く、終了確定時に `result`（および確認できれば `ended`）を記録する。
- [禁止] `Run` を `Job` の外に配置する、または `Run` 内に外出し用の冗長な逆参照を持たせる。
- [必須] `id: string`：実行試行を識別する自動採番 ID（`run-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `started: string`：実作業開始時刻（ISO 8601）。
- [任意] `ended: string`：終了時刻（ISO 8601。終了確定時に時刻を確認できる場合は記録する）。
- [必須] `result: string`（条件付き必須）：試行の結果（例：`succeeded`・`failed`・`interrupted`・`canceled`・`error` 等）。実行中は省略し、**Run の終了確定時は必須**とする。
- [任意] `wait: object`：`waiting` 中の待機・実行制御情報。Job 直下ではなく各 Job 内の `Run.wait` で単一オブジェクトとして保持する（再開位置自体は `Job.resume` に記録する）。
  - `watch: object` [任意]：`kind` と `target` が必須。`url`・`match`・`key` は任意。
  - `target: string` [任意]：待機対象。
  - `condition: string` [任意]：待機解除条件。
  - `since: string` [任意]：待機開始時刻（ISO 8601）。
  - `timeout: string` [任意]：タイムアウト時刻（ISO 8601）。
  - `resolved: string` [任意]：待機が解消・解除された時刻（ISO 8601）。
- [例] 次は実行中の Job が外部操作の結果を `waiting` で待機している `tickets[].jobs[].runs[]` の例（実行中のため `result` と `ended` はまだ無く、再開位置は `Job.resume` に記録している）。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-4",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "ステージング環境へ案内ページを反映する",
      "status": "waiting",
      "jobs": [
        {
          "id": "job-1a2b3c4d-6",
          "title": "ステージング環境へマイグレーションを適用する",
          "criteria": [
            "承認枠内でマイグレーションが正常適用されている"
          ],
          "status": "waiting",
          "resume": "メンテナンス枠の承認後にステップ3のマイグレーション適用から再開する",
          "runs": [
            {
              "id": "run-5e6f7a8b-2",
              "started": "2026-01-01T01:00:00Z",
              "wait": {
                "watch": {"kind": "shell", "target": "approval-queue:staging"},
                "target": "external-approval:staging-slot-7",
                "condition": "メンテナンス枠の開始承認を受け取る",
                "since": "2026-01-01T01:04:30Z",
                "timeout": "2026-01-01T02:00:00Z"
              }
            }
          ]
        }
      ]
    }
  ]
}
```

- [例] 次は正常終了した `Run` を持つ `Job`（終了確定時に `result` と確認できた `ended` を記録し、この時点で `run-5e6f7a8b-1` は閉じる）。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文の初稿を作成する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "必要事項を揃えた案内文を作る",
          "criteria": [
            "日時・会場・申込方法が記載された案内文ドラフトが保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-5e6f7a8b-1",
              "started": "2026-01-01T01:00:00Z",
              "ended": "2026-01-01T01:20:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```

## 9. Handoff（`tickets[].handoff` 単一オブジェクト）

- [定義] `Handoff` は引き継ぎを受け取る `Ticket` の `handoff` フィールドに直接置く ID なし・単一オブジェクトの一時引き継ぎメモ（机に貼る付箋に相当）。次の担当者が読み終えたら役割を終え、消去・置換できる。残したい確定知見は `Knowledge` へ、別件の気づきは `Finding` へ移す。
- [任意] `content: string`：停止位置・障害・注意点・引き継ぎの文脈をまとめた本文（再開に不可欠な条件は `Job.resume` や `depends` 等の正本にも必ず残す）。
- [任意] `updated: string`：最終更新時刻（ISO 8601）。
- [禁止] Handoff に ID を付与する、`Task` 内へ配列で配置する、正式履歴・成果物・再開条件の正本とする、閲覧権限を実行権と同一視する、Handoff にコマンド実行機能を持たせる。
- [禁止] Handoff を理由に、Task 内の無関係な Ticket を直列化する。

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-3",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文の最終表記を照合する",
      "status": "todo",
      "depends": [
        "tkt-c9d0e1f2-1"
      ],
      "handoff": {
        "content": "日時表記と申込URLは照合済み。会場アクセス節の照合前から確認を続けること。最新ドラフトは drafts/invitation-v2.md にある。",
        "updated": "2026-01-01T03:10:00Z"
      },
      "jobs": [
        {
          "id": "job-1a2b3c4d-8",
          "title": "会場アクセス節と申込導線を最終確認する",
          "criteria": [
            "会場アクセス表記が公式案内と一致している"
          ],
          "resume": "会場アクセス節の照合から開始する"
        }
      ]
    }
  ]
}
```

## 10. Artifact（`project.artifacts[]` の要素）

- [定義] `Artifact` は作成した成果物や確認証拠の台帳エントリ。実体メタデータは `Project.artifacts[]` に一元保管し、Task が完了・削除されても棚に残る。`Task` は正式納品物として `Task.artifacts[]` に `art-*` ID を参照し、`Job` は確認証拠として `Job.evidence[]` に `art-*` ID を参照する（`Job` 自身は実体を所有しない）。
- [必須] `id: string`：Artifact の自動採番 ID（`art-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `title: string`：成果物を識別する空でない題名。
- [必須] `kind: string`：成果物の種別（`file`・`url`・`pr`・`commit`・`report`・`image` の6値）。
- [必須] `uri: string`：実体の場所（相対パス、URL、PR/コミット参照等）。
- [必須] `summary: string`：成果物の短い説明。
- [任意] `task: string`：関連する Task の ID（`tsk-*`）。
- [任意] `job: string`：作成元または確認元の Job の ID（`job-*`）。
- [任意] `prev: string`：世代更新時に直前の旧版 Artifact を指す ID（`art-*`）。
- [任意] `status: string`：採用状態（`active`・`replaced` の2値。新規作成時の未指定は `active`）。
- [必須] 世代更新時は旧版の `status` を `"replaced"`、新版を `"active"` にし、新版の `prev` に直前の旧版 ID を記録する。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "artifacts": [
      {
        "id": "art-9a8b7c6d-1",
        "title": "勉強会案内ドラフト第1版",
        "kind": "file",
        "uri": "drafts/invitation-v1.md",
        "summary": "日時と申込先のみを記載した初版ドラフト",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-1",
        "status": "replaced"
      },
      {
        "id": "art-9a8b7c6d-4",
        "title": "勉強会案内確定版",
        "kind": "file",
        "uri": "docs/invitation.md",
        "summary": "会場アクセスと注意事項を反映した確定版案内文",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-8",
        "prev": "art-9a8b7c6d-1",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "勉強会の案内を用意する",
        "criteria": [
          "日時・会場・申込方法が正しい案内文が確定している"
        ],
        "status": "completed",
        "artifacts": [
          "art-9a8b7c6d-4"
        ]
      }
    ]
  }
}
```

## 11. 長期知識 Knowledge（`project.knowledges[]` の要素）

- [任意] Project の `knowledges`（`project.knowledges[]`、空配列時は省略可）に確定済みの知見・手順を残す。
- [必須] Knowledge 本体は `Project.knowledges[]` に永続保管する（Task 完了・削除後も残る）。Knowledge は適用先参照を持たず、Ticket の `knowledges[]` が同じ Project の Knowledge ID（`knw-*`）を参照する。
- [必須] `id: string`：Knowledge の自動採番 ID（`knw-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `content: string`：確定した内容と根拠・判断理由・出典をまとめる。独立した根拠フィールドは持たない（迷い・未確定事項は書かない）。
- [任意] `status: string`：採用状態（`active`・`replaced` の2値。新規作成時の未指定は `active`）。
- [任意] `prev: string`：世代更新時に直前の旧版 Knowledge を指す ID（`knw-*`）。
- [必須] 通常は `active` の版だけを参照する。将来の予定も、その予定を現在の確定方針として保持する場合は `active` とする。
- [必須] 採用中の旧知識を置換する場合は、旧記録の `status: "replaced"` と新記録の `status: "active"`・`prev: "<旧knw-*>"` を同時確定する。
- [必須] 誤字の訂正は現行版を更新し、内容の世代更新は原則として新版作成＋旧版の `replaced` 化で行う。置換済みの版は更新できない。新版を採用するときは Ticket の `knowledges[]` を明示的に更新する。
- [例] 次は過去の記録、現在使う記録、現在の予定を表した例。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "knowledges": [
      {
        "id": "knw-3c4d5e6f-1",
        "content": "申込先を中心に短い案内を作る\n\n理由: 初回の案内作成時に、読む量を減らす方針として採用した。",
        "status": "replaced"
      },
      {
        "id": "knw-3c4d5e6f-2",
        "content": "案内には日時・会場・申込方法をすべて記載する\n\n理由: 初回案内後に日時と会場の質問が相次いだため、必要情報を案内だけで確認できる方針へ変更した。",
        "status": "active",
        "prev": "knw-3c4d5e6f-1"
      },
      {
        "id": "knw-3c4d5e6f-3",
        "content": "次回は案内配信の自動化を検討する予定。\n\n理由: 準備作業を減らすため、次回の検討事項として記録する。効果と運用負担は今後確認する。",
        "status": "active"
      }
    ]
  }
}
```

## 12. 気づきメモ Finding（`project.findings[]` の要素）

- [定義] `Finding` は作業中に見つけた別件の不具合・懸念（`issue`）や改善提案（`proposal`）を、今の作業に関係なくても捨てずに留め置く `Project.findings[]` 配下の永続メモ箱。Task が完了・削除されても Project 配下に残り、方針が確定したものは `Knowledge` への格上げや新規 `Task` / `Ticket` 化を検討する。
- [必須] `id: string`：Finding の自動採番 ID（`fnd-<英数字6桁または8桁>-<1, 2, 3...>` 形式）。
- [必須] `project: string`：所属 Project の ID（`pj-*`）。
- [必須] `kind: string`：種別（`issue`・`proposal` の2値）。
- [必須] `summary: string`：気づきの短い要約。
- [任意] `detail: string`：背景・再現条件・具体的な提案内容などの詳細説明。
- [任意] `paths: array<string>`：関連するファイルパス等の配列（空配列時は省略可）。
- [任意] `fingerprint: string`：同一事象の重複報告をまとめるための照合キー（自動生成または運用規則で付与）。
- [任意] `status: string`：トリアージ状態（`open`・`triaged`・`accepted`・`deferred`・`dismissed`・`resolved` の6値。新規作成時の未指定は `open`）。
- [任意] `tickets: array<string>`：この Finding に関連する Ticket ID（`tkt-*`）の順序付き配列。**先頭が初回の報告 Ticket、末尾が最新の報告 Ticket** となるように追加する。
- [任意] `count: integer`：報告された累積回数（1始まりの正の整数）。同一 `fingerprint` で再発見された場合は新規登録せず `count` を増やし、必要に応じて `tickets` 末尾へ追記する。
- [任意] `reason: string`：却下（`dismissed`）や保留（`deferred`）などの判断理由。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "勉強会の運営",
    "findings": [
      {
        "id": "fnd-2b3c4d5e-1",
        "project": "pj-a1b2c3d4-1",
        "kind": "issue",
        "summary": "申込フォームの案内ページに古い会場地図リンクが残っている",
        "detail": "公開案内の照合作業中に、申込フォーム末尾の参考リンクが旧会場のページを指していることを確認した。",
        "paths": [
          "forms/registration.html"
        ],
        "fingerprint": "stale-venue-map-link:forms/registration.html",
        "status": "triaged",
        "tickets": [
          "tkt-c9d0e1f2-1",
          "tkt-c9d0e1f2-3"
        ],
        "count": 2
      },
      {
        "id": "fnd-2b3c4d5e-2",
        "project": "pj-a1b2c3d4-1",
        "kind": "proposal",
        "summary": "案内テンプレートに開催時刻のタイムゾーン表記欄を設ける",
        "status": "deferred",
        "tickets": [
          "tkt-c9d0e1f2-3"
        ],
        "count": 1,
        "reason": "今回は国内オフライン開催のみのため次回イベント準備時に検討する"
      }
    ]
  }
}
```

## 13. 管理記録（監査イベント履歴）

- [必須] 現在状態と別に、変更前後・主体・時刻・理由・関連実行を外部または運用の監査履歴で追跡する。
- [定義] イベント ID（`id`）・一括操作名（`operation`）・対象 ID（`target`）・変更種別（`event`）・変更前後の値（`from` / `to`）・実行主体（`worker`）・時刻（`timestamp`）・理由（`reason`）・関連実行（`run`）を記録項目として扱う。
- [任意] 管理情報は更新手段側で補完し、同等の監査履歴形式を使う。
- [禁止] 補完できない事実を捏造する、または各階層へ手入力させる。

### 1ファイル統合サンプル（10オブジェクトの連携例）

Knowledge・Artifact・Finding 本体は `project` 配下に置き、Ticket の `knowledges[]` や `Task.artifacts[]`・`Job.evidence[]`・`Finding.tickets[]` で ID 参照する。親 Task の `knowledges[]` は管理・保管用で、Ticket の作業文脈へ継承しない。

```json
{
  "protocol": "TTJ/2.0.0",
  "workers": [
    {
      "id": "wkr-01234abcd",
      "name": "Alpha"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "案内の運営",
    "knowledges": [
      {
        "id": "knw-3c4d5e6f-1",
        "content": "案内には日時・会場・申込先を記載する。理由: 参加者が案内だけで判断できるようにする。",
        "status": "active"
      }
    ],
    "artifacts": [
      {
        "id": "art-9a8b7c6d-1",
        "title": "案内文初稿",
        "kind": "file",
        "uri": "docs/invitation.md",
        "summary": "日時・会場・申込先を記載した案内文",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-1",
        "status": "active"
      }
    ],
    "findings": [
      {
        "id": "fnd-2b3c4d5e-1",
        "project": "pj-a1b2c3d4-1",
        "kind": "proposal",
        "summary": "案内テンプレートの共通化を検討する",
        "status": "open",
        "tickets": [
          "tkt-c9d0e1f2-1"
        ],
        "count": 1
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "案内を用意する",
        "criteria": [
          "案内文の日時・会場・申込先が確定情報と一致する"
        ],
        "status": "doing",
        "artifacts": [
          "art-9a8b7c6d-1"
        ]
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内文を作成する",
      "status": "doing",
      "knowledges": [
        "knw-3c4d5e6f-1"
      ],
      "handoff": {
        "content": "初稿は docs/invitation.md に保存済み。照合ジョブから再開する。",
        "updated": "2026-01-01T01:25:00Z"
      },
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "案内文を作成して照合する",
          "criteria": [
            "日時・会場・申込先が確定情報と一致する"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-9a8b7c6d-1"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-1",
              "started": "2026-01-01T01:00:00Z",
              "ended": "2026-01-01T01:20:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```
