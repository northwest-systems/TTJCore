# UC-01: 基本の実行フロー

### どのような場面か（シナリオ）
`Project` 配下に長寿命の成果目標である `Task`（`project.tasks[]`）を作成し、その Task に紐づく単一 Worker（`wkr-7c8d9e0f1`）担当の `Ticket`（ルート `tickets[]`、`task: "tsk-e5f6a7b8-1"`）と最小実行単位の `Job` 列（`tickets[].jobs[]`）を正式作成する。その後、担当 Worker が `Run` を開始し、確認可能な証拠を `Project.artifacts[]`（`art-*`）に登録して `Job.evidence` と `Task.artifacts` へ紐づけ、作業完了（`status: "completed"` / `Job.result: "passed"` / `Run.result: "succeeded"`）まで一方向に進める最も基本的なシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **`project.tasks[]` とルート `tickets[].jobs[]` の分離と初期状態**：`Task` は `project.tasks[]` に配置し（`Task` 内に `tickets` は持たない）、`Ticket` はルート直下の `tickets[]` に配置して `task`（`tsk-*`）で親 Task を必須参照する。初期 `status` はすべて `"todo"`（未実行 Job の `runs` は空配列のため省略可）。Ticket は `worker`（`wkr-*`）を持ち、`paths`（対象パス）や `exclusions`（その Ticket でやらないこと）で範囲と対象外を明記する（`exclusions` は `Ticket` にのみ配置する）。確定後は担当 Worker（`worker`）と `jobs` 配列の順序・作業定義を変更しない。
- **Run 開始**：対象 Ticket の担当 Worker が現在 Job の内部フィールド `runs`（`tickets[].jobs[].runs[]`）に初回 `Run`（`run-*`）を追加し、実作業開始と同時に Job・Ticket・`todo` の親 Task を一括で `status: "doing"` に遷移させ、`Run.started` を記録する（実行中のため `result` と `ended` はまだ無い）。実行時は `Ticket.exclusions` に記載された対象外作業を行わない。
- **`Artifact` による成果物と確認証拠の分離**：TTJ 2.0.0 では作成した成果物の実体情報を `project.artifacts[]`（`art-*`、`title`, `kind`, `uri`, `summary`, `task`, `job`, `status`）に一元保管する。各 Job の確認証拠は `Job.evidence`（`art-*` の ID 配列）で参照し、Task の正式納品物は `Task.artifacts`（`art-*` の ID 配列）で参照する。
- **完了（`completed` / `succeeded`）と `status` / `result` 分離**：作業工程の完了を Task・Ticket・Job の `status: "completed"` で表し、Job の業務判定を `Job.result`（例：`"passed"`）、実行試行の成功を `Run.result: "succeeded"`（および `ended` 記録）として分離する。

### サンプル JSON パターン

#### パターン 1-A：正式作成直後（`todo`）

```json
{
  "protocol": "TTJ/2.0.0",
  "workers": [
    {
      "id": "wkr-7c8d9e0f1",
      "name": "Worker 01"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "todo",
        "deadline": "2026-02-05T18:00:00+09:00"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "status": "todo",
      "paths": [
        "src/auth/",
        "tests/auth/"
      ],
      "exclusions": [
        "リフレッシュトークン発行エンドポイントの改修は行わない",
        "本番環境の設定ファイルは変更しない"
      ],
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "トークン検証ハンドラを実装する",
          "criteria": [
            "src/auth/verify.ts が作成されビルドが通る"
          ],
          "paths": [
            "src/auth/verify.ts"
          ],
          "status": "todo"
        },
        {
          "id": "job-1a2b3c4d-2",
          "title": "トークン検証ハンドラの単体テストを実行する",
          "criteria": [
            "単体テストが全件合格しテスト結果ログが保存されている"
          ],
          "paths": [
            "tests/auth/verify.test.ts"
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
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "status": "doing",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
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

#### パターン 1-C：全 Job・Ticket・Task の完了確定（`completed` / `Artifact`・`evidence` 連携）

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "artifacts": [
      {
        "id": "art-1a2b3c4d-1",
        "title": "トークン検証ハンドラ実装ファイル",
        "kind": "file",
        "uri": "src/auth/verify.ts",
        "summary": "JWT署名検証とクレーム検査を行うエンドポイントハンドラ",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-1",
        "status": "active"
      },
      {
        "id": "art-1a2b3c4d-2",
        "title": "単体テスト実行レポート",
        "kind": "report",
        "uri": "logs/unit-test-auth-01.log",
        "summary": "トークン検証ハンドラの単体テスト全件合格ログ",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-2",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする",
        "criteria": [
          "エンドポイント実装と単体テストが完了し全件合格している"
        ],
        "status": "completed",
        "artifacts": [
          "art-1a2b3c4d-1",
          "art-1a2b3c4d-2"
        ]
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "トークン検証ハンドラを実装し単体テストを通す",
      "exclusions": [
        "リフレッシュトークン発行エンドポイントの改修は行わない",
        "本番環境の設定ファイルは変更しない"
      ],
      "status": "completed",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "トークン検証ハンドラを実装する",
          "criteria": [
            "src/auth/verify.ts が作成されビルドが通る"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-1a2b3c4d-1"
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
          "title": "トークン検証ハンドラの単体テストを実行する",
          "criteria": [
            "単体テストが全件合格しテスト結果ログが保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-1a2b3c4d-2"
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
