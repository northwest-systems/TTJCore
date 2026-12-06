# JSON 形式

JSON の作成・編集・検証を行う場合に読む。

ルートは `protocol`、`workers`、`project`、`tickets` の4キー。`protocol` は `"TTJ/2.0.0"`。`project` は単一オブジェクト、その他の集合は配列とする。空配列と未記載の `project` は省略でき、読み込み時の省略配列は空として扱う。子レコードへ版情報を転記しない。

| 配置 | 内容 |
| --- | --- |
| `workers[]` | Worker 本体（`wkr-*`） |
| `project.knowledges[]` | Knowledge 本体（`knw-*`） |
| `project.artifacts[]` | Artifact 本体（`art-*`） |
| `project.findings[]` | Finding 本体（`fnd-*`） |
| `project.tasks[]` | Task 本体（`tsk-*`） |
| `tickets[]` | `task` で Task を参照する Ticket 本体（`tkt-*`） |
| `tickets[].handoff` | 受け取り Ticket に置く ID なしの揮発性 Handoff |
| `tickets[].jobs[]` | 実行順の Job 本体（`job-*`） |
| `tickets[].jobs[].runs[]` | 任意の実行試行（`run-*`） |
| `Task.knowledges[]` / `Ticket.knowledges[]` | Knowledge ID 参照 |
| `Task.artifacts[]` | 正式納品物としての Artifact ID 参照 |
| `Job.evidence[]` | 確認証拠としての Artifact ID 参照 |
| `Finding.tickets[]` | 関連 Ticket ID 参照 |

Task に `tickets`・`jobs`・`project`・`handoff`・`resume` を持たせない。Ticket に `artifacts`・`resume` を持たせず、Job に `artifacts` や `run` フラグを持たせない。Job・Run に親 ID や順序番号を重複記入せず、`Ticket.jobs` を ID 配列と別実体へ分離しない。Task 側と Ticket 側の分割ファイルでも同じルート形式を使う。

| レコード | 必須項目 | 任意・条件付き項目 |
| --- | --- | --- |
| Worker (`wkr-`) | `id`, `name` | — |
| Project (`pj-`) | `id`, `name` | `knowledges`, `tasks`, `artifacts`, `findings` |
| Task (`tsk-`) | `id`, `title`, `criteria` | `knowledges`, `status`, `deadline`, `artifacts` |
| Ticket (`tkt-`) | `id`, `task`, `worker`, `title`, `jobs` | `status`, `block`, `paths`, `permissions`, `noask`, `exclusions`, `depends`, `refs`, `knowledges`, `result`, `handoff`, `appended`。`canceled` の場合は `reason` 必須、`blocked` の場合は `block` |
| Job (`job-`) | `id`, `title`, `criteria` | `paths`, `instructions`, `status`, `block`, `result`, `resume`, `evidence`, `runs`（`blocked` の場合は `block`） |
| Run (`run-`) | `id`, `started` | `ended`, `wait`（終了確定時は `result` 必須） |
| Knowledge (`knw-`) | `id`, `content` | `status`（`active` \| `replaced`）, `prev` |
| Artifact (`art-`) | `id`, `title`, `kind`, `uri`, `summary` | `task`, `job`, `prev`, `status`（`active` \| `replaced`） |
| Finding (`fnd-`) | `id`, `kind`, `summary` | `detail`, `paths`, `fingerprint`, `status`, `tickets`, `count`, `reason` |
| Handoff（ID なし） | — | `content`, `updated` |

- すべてのフィールド名は単一語とする。旧形式の複合語フィールド名（アンダースコア連結名など）は使わない。
- `Task`・`Ticket`・`Job` の `title` は空でない文字列。`Task`・`Job` の `criteria` は空でない文字列配列。
- `status`（WorkStatus）の初期値は `todo`（`todo` / `doing` / `waiting` / `paused` / `blocked` / `completed` / `canceled` の7値）。
- `block` は `ambiguity` / `defect` / `dependency` / `external` の4値。
- `Ticket.paths`・`Job.paths`・`Finding.paths` は対象パス配列。`Ticket.permissions`・`Ticket.noask`・`Ticket.exclusions` は文字列配列。`Ticket.appended` は Job 追加の実行記録。
- `depends` は `Ticket` ID 配列。`refs` の各要素は `ticket`（必須）と任意の `kind`・`note` を持つ。`Task.artifacts` と `Job.evidence` は `Artifact` ID 配列。
- `Knowledge` と `Artifact` の `status` は `active`（初期値）または `replaced`、直前の旧版 ID を `prev` で参照する。
- `Artifact.kind` は `file` / `url` / `pr` / `commit` / `report` / `image`。
- `Finding.kind` は `issue` / `proposal`、`Finding.status` は `open` / `triaged` / `accepted` / `deferred` / `dismissed` / `resolved`。
- `Run.wait` は配列にせず単一オブジェクトとし、`target`・`condition`・`since`・`timeout`・`resolved`・`watch` を保持する（再開位置は `Job.resume` に記録）。`deadline`・日時にはタイムゾーンを付ける。
- `pj-`・`tsk-`・`tkt-`・`job-`・`run-`・`knw-`・`art-`・`fnd-` は各接頭辞と固有系列・連番（`wkr-` は固有英数字）で識別する。Session 情報は TTJ JSON に保存しない。

長期資産の更新規則は [長期資産（Knowledge・Artifact・Finding）](knowledge.md)、Run の制約は [Run](runs.md) を読む。
