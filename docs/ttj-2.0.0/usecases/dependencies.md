# UC-03: Ticket 間の依存関係（`depends`）とブロック解除

### どのような場面か（シナリオ）
後続 Ticket が先行 Ticket の完了を前提としている場面。先行 Ticket が未完了（あるいは先行 Ticket が中止となり継続不能な `blocked` 状態）のため後続 Ticket が開始を阻まれている状態から、先行 Ticket（または代替 Ticket）の `completed` 確定によってブロックが解除され、後続 Ticket が実行可能な `"todo"` へ遷移するシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **実行依存フィールド名 `depends`**：実行依存は `Ticket.depends`（前提 Ticket ID `tkt-*` の配列）として記述する。情報共有専用の `refs`（要素は `{ ticket, kind?, note? }`）とは明確に区別し、循環依存は厳禁とする。
- **先行 Ticket 未完了時の状態（計画内待機 `waiting` と計画外障害 `blocked` + `block`）**：
  1. **通常の先行 Ticket 完了待ち**：先行 Ticket が進行中（`todo` / `doing` 等）の間、後続 Ticket は計画内の前提待機として `status: "waiting"` とし、先行 Ticket が `status: "completed"` になった時点で依存評価により `waiting → todo` へ解除される。
  2. **先行 Ticket の中止や成果物欠落による `blocked` とその解除**：先行 Ticket（例：`tkt-3c4d5e6f-1`）が `status: "canceled"`（`reason` に中止理由を記録）になった場合など、現行計画のままでは継続不能になったとき、後続 Ticket（`tkt-3c4d5e6f-3`）は `status: "blocked"` に遷移し `block: "dependency"` を設定する（再開条件や手順の補足は `Job.resume` や `Ticket.handoff` にも記録する）。その後、代替の先行 Ticket（`tkt-3c4d5e6f-2`）が完了して成果物 `Artifact`（`art-*`）が登録され、後続 Ticket の `depends` 更新と課題解消が確認された時点で `block` を外し `blocked → todo` へ遷移してブロック解除する。

### サンプル JSON パターン

#### パターン 3-A：先行 Ticket 中止により後続 Ticket が `blocked`（`block: "dependency"`）で停止中

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-3",
        "title": "監査ログ用テーブルを追加しマイグレーションを適用する",
        "criteria": [
          "確定スキーマによるマイグレーションが正常適用されている"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-3c4d5e6f-1",
      "task": "tsk-e5f6a7b8-3",
      "worker": "wkr-7c8d9e0f1",
      "title": "新テーブルのスキーマ定義を作成する",
      "status": "canceled",
      "reason": "旧仕様のカラム設計に不整合が判明したため中止。tkt-3c4d5e6f-2 で再作成する。",
      "jobs": [
        {
          "id": "job-3c4d5e6f-1",
          "title": "初期スキーマ定義SQLを作成する",
          "criteria": [
            "db/schema-v1.sql が保存されている"
          ],
          "status": "canceled"
        }
      ]
    },
    {
      "id": "tkt-3c4d5e6f-2",
      "task": "tsk-e5f6a7b8-3",
      "worker": "wkr-7c8d9e0f1",
      "title": "修正仕様に基づきスキーマ定義を確定する",
      "status": "doing",
      "refs": [
        {
          "ticket": "tkt-3c4d5e6f-1",
          "kind": "rerun_of",
          "note": "カラム型修正後の再作成"
        }
      ],
      "jobs": [
        {
          "id": "job-3c4d5e6f-2",
          "title": "改訂版スキーマ定義SQLを作成し検証する",
          "criteria": [
            "db/schema-v2.sql が作成され構文検証を通過している"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-3c4d5e6f-1",
              "started": "2026-02-01T11:00:00Z"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-3c4d5e6f-3",
      "task": "tsk-e5f6a7b8-3",
      "worker": "wkr-7c8d9e0f2",
      "title": "確定スキーマを用いてマイグレーションを実行する",
      "status": "blocked",
      "block": "dependency",
      "depends": [
        "tkt-3c4d5e6f-1"
      ],
      "handoff": {
        "content": "前提の tkt-3c4d5e6f-1 が中止されたため待機中。代替 Ticket tkt-3c4d5e6f-2 の completed 後に depends を差し替えて開始する。",
        "updated": "2026-02-01T11:02:00Z"
      },
      "jobs": [
        {
          "id": "job-3c4d5e6f-3",
          "title": "マイグレーションを適用しテーブル構造を確認する",
          "criteria": [
            "マイグレーションがエラーなく適用されている"
          ],
          "status": "todo",
          "resume": "代替の先行Ticket tkt-3c4d5e6f-2 完了と確定スキーマ Artifact の確認後に着手する"
        }
      ]
    }
  ]
}
```

#### パターン 3-B：代替先行 Ticket の完了（`completed`）に伴い後続 Ticket が `"todo"` へブロック解除された状態

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "artifacts": [
      {
        "id": "art-3c4d5e6f-1",
        "title": "改訂版スキーマ定義SQL",
        "kind": "file",
        "uri": "db/schema-v2.sql",
        "summary": "カラム型を修正し構文検証を通過した監査ログ用テーブル定義",
        "task": "tsk-e5f6a7b8-3",
        "job": "job-3c4d5e6f-2",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-3",
        "title": "監査ログ用テーブルを追加しマイグレーションを適用する",
        "criteria": [
          "確定スキーマによるマイグレーションが正常適用されている"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-3c4d5e6f-2",
      "task": "tsk-e5f6a7b8-3",
      "worker": "wkr-7c8d9e0f1",
      "title": "修正仕様に基づきスキーマ定義を確定する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-3c4d5e6f-2",
          "title": "改訂版スキーマ定義SQLを作成し検証する",
          "criteria": [
            "db/schema-v2.sql が作成され構文検証を通過している"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-3c4d5e6f-1"
          ],
          "runs": [
            {
              "id": "run-3c4d5e6f-1",
              "started": "2026-02-01T11:00:00Z",
              "ended": "2026-02-01T11:15:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-3c4d5e6f-3",
      "task": "tsk-e5f6a7b8-3",
      "worker": "wkr-7c8d9e0f2",
      "title": "確定スキーマを用いてマイグレーションを実行する",
      "status": "todo",
      "depends": [
        "tkt-3c4d5e6f-2"
      ],
      "refs": [
        {
          "ticket": "tkt-3c4d5e6f-1",
          "kind": "related",
          "note": "旧前提 tkt-3c4d5e6f-1 の中止に伴い前提を tkt-3c4d5e6f-2 に更新済み"
        }
      ],
      "jobs": [
        {
          "id": "job-3c4d5e6f-3",
          "title": "マイグレーションを適用しテーブル構造を確認する",
          "criteria": [
            "マイグレーションがエラーなく適用されている"
          ],
          "status": "todo"
        }
      ]
    }
  ]
}
```
