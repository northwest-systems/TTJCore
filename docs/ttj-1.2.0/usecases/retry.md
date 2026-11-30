# UC-05: Job の失敗（`failed`）と同一 Ticket・同一 Worker 内での再試行

### どのような場面か（シナリオ）
Job の 1 回目の実行試行（`run-5a6b7c8d-1`）が一時的な通信エラーやタイムアウトで失敗（`Run.result: "failed"`）したものの、同じ作業計画（同一 Ticket・同一 Worker・同一 Job）のまま回復可能であるため、失敗した旧 Run を閉じて新しい Run（`run-5a6b7c8d-2`）を追加・実行するシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **回復可能な中断と Job `status: "doing"` の維持**：Run が 1 回失敗・終了しただけで即座に Job や Ticket を `completed`・`canceled`・`blocked` にしてはならない（[規格本文](../specification.md) 第8.2節）。同一計画・同一 Worker で再試行できる間は Job・Ticket ともに `status: "doing"` を維持する。
- **旧 Run の閉鎖と新 Run の追加**：旧 Run（`run-5a6b7c8d-1`）の終了確定時に `result: "failed"`（および `ended`）を記録して閉じ、前の実行が停止（または残存副作用がない安全条件）していることを確認した上で、同一 Ticket（`tkt-5e6f7a8b-1`）・同一 Workerで当該 Job（`job-5e6f7a8b-1`）の `runs` 配列に新しい `Run`（`run-5a6b7c8d-2`）を追加して再試行する。

### サンプル JSON パターン

#### パターン 5-A：1回目の Run（`run-5a6b7c8d-1`）が `failed` で閉鎖された直後

```json
{
  "protocol": "TTJ/1.2.0",
  "tickets": [
    {
      "id": "tkt-5e6f7a8b-1",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "ステージング環境で結合検証を実行する",
      "status": "doing",
      "jobs": [
        {
          "id": "job-5e6f7a8b-1",
          "run": true,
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
  "protocol": "TTJ/1.2.0",
  "tickets": [
    {
      "id": "tkt-5e6f7a8b-1",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "ステージング環境で結合検証を実行する",
      "status": "doing",
      "jobs": [
        {
          "id": "job-5e6f7a8b-1",
          "run": true,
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

---
