# UC-05: Job の失敗と同一 Ticket・同一 Worker 内での再試行

### どのような場面か（シナリオ）
Job の 1 回目の実行試行（`run-5a6b7c8d-1`）が一時的な通信エラーやタイムアウトで失敗（`Run.result: "failed"`）したものの、同じ作業計画（同一 Ticket・同一 Worker・同一 Job）のまま回復可能であるため、失敗した旧 Run を閉じて新しい Run（`run-5a6b7c8d-2`）を追加・実行するシナリオ。あわせて、再試行で回復できない不具合が判明した場合に `blocked`（`block: "defect"`）や `Finding`（`fnd-*`）へ切り替える判断基準も示す。

### 規格上のポイント（どの状態・フィールドを使うか）
- **回復可能な中断と `status: "doing"` の維持**：Run が 1 回失敗・終了しただけで即座に Job や Ticket を `completed`・`canceled`・`blocked` にしてはならない。同一計画・同一 Worker で再試行できる間は Job・Ticket ともに `status: "doing"` を維持し、再開条件を `Job.resume` に記録する。
- **旧 Run の閉鎖と新 Run の追加**：旧 Run（`run-5a6b7c8d-1`）の終了確定時に `result: "failed"`（および `ended`）を記録して閉じ、前の実行が停止（または残存副作用がない安全条件）していることを確認した上で、同一 Ticket（`tkt-5e6f7a8b-1`）・同一 Worker で当該 Job（`job-5e6f7a8b-1`）の `runs` 配列に新しい `Run`（`run-5a6b7c8d-2`）を追加して再試行する。
- **再試行上限や実装欠陥による `blocked`（`block: "defect"`）との切り分け**：複数回の再試行でも解消しない恒久障害やコード上の不具合が原因と判明した場合は、`Job.status`（および必要に応じ `Ticket.status`）を `"blocked"` にし、`block: "defect"` を記録する。別件の既存バグを発見した場合は `project.findings[]` に `kind: "issue"` の `Finding` として切り出す。

### サンプル JSON パターン

#### パターン 5-A：1回目の Run（`run-5a6b7c8d-1`）が `failed` で閉鎖された直後

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-5e6f7a8b-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "ステージング環境で結合検証を実行する",
      "status": "doing",
      "jobs": [
        {
          "id": "job-5e6f7a8b-1",
          "title": "結合テストスイートを実行し全件成功を確認する",
          "criteria": [
            "結合テスト全12ケースが成功し結果レポートが保存されている"
          ],
          "status": "doing",
          "resume": "一時的な接続タイムアウト解消を確認して同一Jobを新Runで再試行する",
          "runs": [
            {
              "id": "run-5a6b7c8d-1",
              "started": "2026-02-01T13:00:00Z",
              "ended": "2026-02-01T13:04:00Z",
              "result": "failed"
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 5-B：同一 Ticket・同一 Worker 内で新 Run（`run-5a6b7c8d-2`）を追加して再試行中

```json
{
  "protocol": "TTJ/2.0.0",
  "tickets": [
    {
      "id": "tkt-5e6f7a8b-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "ステージング環境で結合検証を実行する",
      "status": "doing",
      "jobs": [
        {
          "id": "job-5e6f7a8b-1",
          "title": "結合テストスイートを実行し全件成功を確認する",
          "criteria": [
            "結合テスト全12ケースが成功し結果レポートが保存されている"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-5a6b7c8d-1",
              "started": "2026-02-01T13:00:00Z",
              "ended": "2026-02-01T13:04:00Z",
              "result": "failed"
            },
            {
              "id": "run-5a6b7c8d-2",
              "started": "2026-02-01T13:06:00Z"
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 5-C：再試行で回復できない不具合と判明し `blocked`（`block: "defect"`）および `Finding` を記録した例

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "findings": [
      {
        "id": "fnd-5a6b7c8d-1",
        "project": "pj-a1b2c3d4-1",
        "kind": "issue",
        "summary": "結合テスト用モックサーバーのコネクションプールが枯渇して503を返す",
        "detail": "run-5a6b7c8d-1 / run-5a6b7c8d-2 の双方でケース8以降が連続503となり、接続リークが疑われる。",
        "paths": [
          "tests/fixtures/mock-server.ts"
        ],
        "fingerprint": "issue:mock-server-pool-exhaustion",
        "status": "open",
        "tickets": [
          "tkt-5e6f7a8b-1"
        ],
        "count": 1
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "認証トークン検証エンドポイントを実装して公開可能にする",
        "criteria": [
          "結合テスト全12ケースが成功している"
        ],
        "status": "blocked"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-5e6f7a8b-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f1",
      "title": "ステージング環境で結合検証を実行する",
      "status": "blocked",
      "block": "defect",
      "jobs": [
        {
          "id": "job-5e6f7a8b-1",
          "title": "結合テストスイートを実行し全件成功を確認する",
          "criteria": [
            "結合テスト全12ケースが成功し結果レポートが保存されている"
          ],
          "status": "blocked",
          "block": "defect",
          "resume": "モックサーバーの接続リーク（fnd-5a6b7c8d-1）修正後にケース8から再検証する",
          "runs": [
            {
              "id": "run-5a6b7c8d-1",
              "started": "2026-02-01T13:00:00Z",
              "ended": "2026-02-01T13:04:00Z",
              "result": "failed"
            },
            {
              "id": "run-5a6b7c8d-2",
              "started": "2026-02-01T13:06:00Z",
              "ended": "2026-02-01T13:10:00Z",
              "result": "failed"
            }
          ]
        }
      ]
    }
  ]
}
```
