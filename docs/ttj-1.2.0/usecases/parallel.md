# UC-02: 複数 Worker による並列実行とファイル分割パターン

### どのような場面か（シナリオ）
同一の `Task`（`tsk-e5f6a7b8-2`）に対して、互いに実行依存を持たない独立した複数の `Ticket`（バックエンド実装 `tkt-2a3b4c5d-1` とフロントエンド実装 `tkt-2a3b4c5d-2`、ともに `task_id: "tsk-e5f6a7b8-2"`）を作成し、`wkr-7c8d9e0f-1`と `wkr-7c8d9e0f-2`がそれぞれの Ticket で並行して `Run` を同時実行するシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **Ticket ごとの担当 Worker固定と分割**：1つの Ticket に複数 Worker を設定することは禁止されているため、複数 Worker（`wkr-7c8d9e0f-1`, `wkr-7c8d9e0f-2`）が分担する場合は Worker ごとに別 Ticket を作成し、それぞれ不変の `task_id`・`worker_id` を設定する。各 Ticket の `exclusions` に相手側スコープ（やらないこと）を明記することで、並列実行時の変更衝突や重複作業を防ぐ。
- **チケット単位のファイル分割による排他操作（単一スキーマ・空配列省略）**：ルートで `project.tasks[]` と `tickets[].jobs[].runs[]` が分離されており空配列は記載を省略できるため、**100% 同一のルート JSON スキーマ** のまま以下のようにファイルを分割して各 Worker が自分の Ticket ファイルだけを排他更新できる。
  1. **Task 側のファイル**：`protocol` と単一オブジェクト `project`（必要に応じて `workers`）のみを記載し、`tickets` は省略（`Task` 内にも `tickets` や `jobs` の記載は一切なし）。
  2. **各 Worker の Ticket ファイル**：`protocol` と `tickets`（自分が担当する Ticket とその `jobs[].runs[]`）のみを記載し、`project`, `workers` は省略。`task_id` で親 Task に紐づく。
- **並列実行の非阻害**：一方の Ticket が `waiting` や `blocked` になったり、Task 内に別 Ticket の申し送りが残っていたりしても、無関係な独立 Ticket の開始・並行実行を遮ったり直列化したりしてはならない（[規格本文](../specification.md) 第6節・第8.2節・第9.1節・禁止事項 #16）。

### サンプル JSON パターン

#### パターン 2-A：チケット単位でファイルを分割して並列・排他操作する場合

1. **Task 側の管理ファイル（`project.tasks[]` のみで `tickets` / `jobs` の記載なし）**

```json
{
  "protocol": "TTJ/1.2.0",
  "workers": [
    {
      "id": "wkr-7c8d9e0f-1",
      "name": "Worker 01"
    },
    {
      "id": "wkr-7c8d9e0f-2",
      "name": "Worker 02"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-2",
        "criteria": [
          "検索APIエンドポイントと検索画面コンポーネントの双方がテストを通過している"
        ],
        "status": "doing",
        "title": "検索APIと検索UIを実装する"
      }
    ]
  }
}
```

2. **Worker 01 担当の Ticket ファイル（`tickets[].jobs[].runs[]` のみで `task_id` 付き）**

```json
{
  "protocol": "TTJ/1.2.0",
  "tickets": [
    {
      "id": "tkt-2a3b4c5d-1",
      "task_id": "tsk-e5f6a7b8-2",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "検索APIエンドポイントを実装する",
      "exclusions": [
        "フロントエンドの検索UIコンポーネント（src/ui/）は変更しない"
      ],
      "status": "doing",
      "jobs": [
        {
          "id": "job-2b3c4d5e-1",
          "run": true,
          "title": "検索APIエンドポイントを実装し単体テストを通す",
          "criteria": [
            "検索APIの単体テストが全件合格している"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-2b3c4d5e-1",
              "started": "2026-02-01T10:01:00Z"
            }
          ]
        }
      ]
    }
  ]
}
```

3. **Worker 02 担当の Ticket ファイル（`tickets[].jobs[].runs[]` のみで `task_id` 付き）**

```json
{
  "protocol": "TTJ/1.2.0",
  "tickets": [
    {
      "id": "tkt-2a3b4c5d-2",
      "task_id": "tsk-e5f6a7b8-2",
      "worker_id": "wkr-7c8d9e0f-2",
      "title": "検索UIコンポーネントを実装する",
      "exclusions": [
        "バックエンドの検索API実装（src/api/）およびDBスキーマは変更しない"
      ],
      "status": "doing",
      "jobs": [
        {
          "id": "job-2b3c4d5e-2",
          "run": true,
          "title": "検索UIコンポーネントを実装し単体テストを通す",
          "criteria": [
            "検索UIコンポーネントのテストが全件合格している"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-2b3c4d5e-2",
              "started": "2026-02-01T10:01:30Z"
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 2-B：1つのファイルにまとめて記載する場合

```json
{
  "protocol": "TTJ/1.2.0",
  "workers": [
    {
      "id": "wkr-7c8d9e0f-1",
      "name": "Worker 01"
    },
    {
      "id": "wkr-7c8d9e0f-2",
      "name": "Worker 02"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-2",
        "criteria": [
          "検索APIエンドポイントと検索画面コンポーネントの双方がテストを通過している"
        ],
        "status": "doing",
        "title": "検索APIと検索UIを実装する"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-2a3b4c5d-1",
      "task_id": "tsk-e5f6a7b8-2",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "検索APIエンドポイントを実装する",
      "exclusions": [
        "フロントエンドの検索UIコンポーネント（src/ui/）は変更しない"
      ],
      "status": "doing",
      "jobs": [
        {
          "id": "job-2b3c4d5e-1",
          "run": true,
          "title": "検索APIエンドポイントを実装し単体テストを通す",
          "criteria": [
            "検索APIの単体テストが全件合格している"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-2b3c4d5e-1",
              "started": "2026-02-01T10:01:00Z"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-2a3b4c5d-2",
      "task_id": "tsk-e5f6a7b8-2",
      "worker_id": "wkr-7c8d9e0f-2",
      "title": "検索UIコンポーネントを実装する",
      "exclusions": [
        "バックエンドの検索API実装（src/api/）およびDBスキーマは変更しない"
      ],
      "status": "doing",
      "jobs": [
        {
          "id": "job-2b3c4d5e-2",
          "run": true,
          "title": "検索UIコンポーネントを実装し単体テストを通す",
          "criteria": [
            "検索UIコンポーネントのテストが全件合格している"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-2b3c4d5e-2",
              "started": "2026-02-01T10:01:30Z"
            }
          ]
        }
      ]
    }
  ]
}
```

---
