# UC-01: 基本の実行フロー

### どのような場面か（シナリオ）
`Project` 配下に長寿命の成果目標である `Task`（`project.tasks[]`）を作成し、その Task に紐づく単一 Worker（`wkr-7c8d9e0f-1`）担当の `Ticket`（ルート `tickets[]`、`task_id: "tsk-e5f6a7b8-1"`）と最小実行単位の `Job` 列（`tickets[].jobs[]`）を正式作成する。その後、担当 Worker が `Run` を開始し、確認可能な証拠に基づいて作業完了（`status: "completed"` / `Run.result: "succeeded"`）まで一方向に進める最も基本的なシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **`project.tasks[]` とルート `tickets[].jobs[]` の分離と初期状態**：`Task` は `project.tasks[]` に配置し（`Task` 内に `tickets` は持たない）、`Ticket` はルート直下の `tickets[]` に配置して `task_id`（`tsk-*`）で親 Task を必須参照する。初期 `status` はすべて `"todo"`（未実行 Job の `runs` は空配列のため省略可）。Ticket は `worker_id`（`wkr-*`）を持ち、任意フィールド `exclusions` で「その Ticket でやらないこと（対象外・除外事項）」を明記して認識すり合わせ精度を高める（`exclusions` は `Ticket` にのみ配置し、`Job` には置かない）。確定後は担当 Worker と既存 Job の定義・順序を固定する。
- **Run 開始**：作成時に Run を使うと指定した現在 Job の内部フィールド `runs`（`tickets[].jobs[].runs[]`）に初回 `Run`（`run-*`）を追加し、実作業開始と同時に Job・Ticket・`todo` の親 Task を一括で `status: "doing"` に遷移させ、`Run.started` を記録する（実行中のため `result` と `ended` はまだ無い）。実行時は `Ticket.exclusions` に記載された対象外作業を行わない。
- **完了（completed / succeeded）と `status` / `result` 分離**：TTJ 1.2.0 では「作業工程の完了」を Task・Ticket・Job の `status: "completed"` で表し、Job の業務判定を `Job.result`（例：`"passed"`）、実行試行の成功を `Run.result: "succeeded"`（および `ended` 記録）として明確に分離する。

### サンプル JSON パターン

#### パターン 1-A：正式作成直後（`todo`）

```json
{
  "protocol": "TTJ/1.2.0",
  "workers": [
    {
      "id": "wkr-7c8d9e0f-1",
      "name": "Worker 01"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "todo",
        "deadline": "2026-02-05T18:00:00+09:00",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "exclusions": [
        "リフレッシュトークン発行エンドポイントの改修は行わない",
        "本番環境の設定ファイルは変更しない"
      ],
      "status": "todo",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "run": true,
          "title": "トークン検証ハンドラを実装する",
          "criteria": [
            "src/auth/verify.ts が作成されビルドが通る"
          ],
          "status": "todo"
        },
        {
          "id": "job-1a2b3c4d-2",
          "run": true,
          "title": "トークン検証ハンドラの単体テストを実行する",
          "criteria": [
            "単体テストが全件合格しテスト結果ログが保存されている"
          ],
          "status": "todo"
        }
      ]
    }
  ]
}
```

#### パターン 1-B：最初の Job の Run 実行中（`doing`）

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "doing",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "status": "doing",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "run": true,
          "title": "トークン検証ハンドラを実装する",
          "criteria": [
            "src/auth/verify.ts が作成されビルドが通る"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-5e6f7a8b-1",
              "started": "2026-02-01T09:05:00Z"
            }
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "run": true,
          "title": "トークン検証ハンドラの単体テストを実行する",
          "criteria": [
            "単体テストが全件合格しテスト結果ログが保存されている"
          ],
          "status": "todo"
        }
      ]
    }
  ]
}
```

#### パターン 1-C：全 Job・Ticket・Task の完了確定（`completed` / `succeeded`）

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "completed",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "exclusions": [
        "リフレッシュトークン発行エンドポイントの改修は行わない",
        "本番環境の設定ファイルは変更しない"
      ],
      "status": "completed",
      "artifacts": [
        "src/auth/verify.ts",
        "logs/unit-test-auth-01.log"
      ],
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "run": true,
          "title": "トークン検証ハンドラを実装する",
          "criteria": [
            "src/auth/verify.ts が作成されビルドが通る"
          ],
          "status": "completed",
          "result": "passed",
          "artifacts": [
            "src/auth/verify.ts"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-1",
              "started": "2026-02-01T09:05:00Z",
              "ended": "2026-02-01T09:20:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "run": true,
          "title": "トークン検証ハンドラの単体テストを実行する",
          "criteria": [
            "単体テストが全件合格しテスト結果ログが保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "artifacts": [
            "logs/unit-test-auth-01.log"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-2",
              "started": "2026-02-01T09:21:00Z",
              "ended": "2026-02-01T09:30:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```

---
