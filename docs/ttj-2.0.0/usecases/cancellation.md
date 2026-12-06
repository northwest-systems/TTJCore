# UC-08: 単独 Job の中止（`canceled`）と Task 全体の中止

### どのような場面か（シナリオ）
Ticket 内の特定の不要になった Job だけを `canceled` にして実行中の Run を閉鎖しつつ同一 Ticket・同一 Worker で後続 Job を続行するケースと、方針変更等により Task 全体（および配下の未終端 Ticket・Job）を一括で `canceled` にするケースの対比シナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **単独 Job の中止（後続 Job を続ける場合）**：
  - 対象 Job を `status: "canceled"` に確定すると同時に、実行中の Run があれば終了（`Run.result: "canceled"` 等を記録して閉鎖）し、停止要求を発行する。
  - 後続 Job の新 Run を開始する前に、前の Job の実行が停止（または残存副作用がない安全条件）していることを確認する。全 Job が `completed` または `canceled` になれば Ticket は `status: "completed"` に集約される（ただし中止した Job の目標を達成したとはみなさない）。
- **Task 全体（または Ticket 全体）の中止**：
  - 親 Task を `status: "canceled"` にすると、`task` でその Task に属する**未終端の Ticket・Job もすべて同時に `status: "canceled"`** に確定し、実行中の Run も閉鎖する（既に `completed` になっていた終端済みの子孫や登録済みの `Project.artifacts[]` は変更せず保持する）。
  - 中止された各 Ticket には **`reason`（中止理由）の記録が必須**。Ticket 自身の中止は全 Job 終端による `completed` 集約より常に優先される。

### サンプル JSON パターン

#### パターン 8-A：単独 Job（`job-8b9c0d1e-2`）のみを中止し、同一 Ticket・同一 Worker で後続 Job（`job-8b9c0d1e-3`）を完了させたパターン

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-6",
        "title": "プレビュー環境を構築して動作確認を完了する",
        "criteria": [
          "プレビュー環境のヘルスチェックが成功している"
        ],
        "status": "completed"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-8b9c0d1e-1",
      "task": "tsk-e5f6a7b8-6",
      "worker": "wkr-7c8d9e0f1",
      "title": "プレビュー環境を構築し疎通を確認する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-8b9c0d1e-1",
          "title": "プレビュー用コンテナを起動する",
          "criteria": [
            "コンテナがRunning状態である"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-8b9c0d1e-1",
              "started": "2026-02-01T16:00:00Z",
              "ended": "2026-02-01T16:09:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-8b9c0d1e-2",
          "title": "旧形式のデモ用シードデータを投入する",
          "criteria": [
            "シードデータが投入されている"
          ],
          "status": "canceled",
          "result": "canceled",
          "runs": [
            {
              "id": "run-8b9c0d1e-2",
              "started": "2026-02-01T16:10:00Z",
              "ended": "2026-02-01T16:11:00Z",
              "result": "canceled"
            }
          ]
        },
        {
          "id": "job-8b9c0d1e-3",
          "title": "プレビュー環境のヘルスチェックを実行する",
          "criteria": [
            "/healthz が 200 OK を返す"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-8b9c0d1e-3",
              "started": "2026-02-01T16:12:00Z",
              "ended": "2026-02-01T16:15:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 8-B：Task 全体を中止（`canceled`）し、未終端の子孫中止を同時確定したパターン

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "artifacts": [
      {
        "id": "art-8b9c0d1e-1",
        "title": "CSVフォーマット仕様書",
        "kind": "file",
        "uri": "docs/csv-spec.md",
        "summary": "旧CSVエクスポート機能のフォーマット仕様ドラフト",
        "task": "tsk-e5f6a7b8-7",
        "job": "job-8b9c0d1e-4",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-7",
        "title": "旧CSVエクスポート機能を追加する",
        "criteria": [
          "CSV出力APIとバッチ処理が稼働している"
        ],
        "status": "canceled"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-8b9c0d1e-2",
      "task": "tsk-e5f6a7b8-7",
      "worker": "wkr-7c8d9e0f1",
      "title": "CSVフォーマット仕様を策定する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-8b9c0d1e-4",
          "title": "CSVフォーマット仕様書を作成する",
          "criteria": [
            "docs/csv-spec.md が作成されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-8b9c0d1e-1"
          ],
          "runs": [
            {
              "id": "run-8b9c0d1e-4",
              "started": "2026-02-01T15:00:00Z",
              "ended": "2026-02-01T15:30:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-8b9c0d1e-3",
      "task": "tsk-e5f6a7b8-7",
      "worker": "wkr-7c8d9e0f2",
      "title": "CSV出力バッチを実装する",
      "status": "canceled",
      "reason": "製品ロードマップ変更により旧CSVエクスポート機能の開発自体が中止（tsk-e5f6a7b8-7 canceled）となったため。",
      "jobs": [
        {
          "id": "job-8b9c0d1e-5",
          "title": "CSV出力バッチを実装する",
          "criteria": [
            "バッチ処理コードがビルドを通過する"
          ],
          "status": "canceled",
          "result": "canceled",
          "runs": [
            {
              "id": "run-8b9c0d1e-5",
              "started": "2026-02-01T16:00:00Z",
              "ended": "2026-02-01T16:20:00Z",
              "result": "canceled"
            }
          ]
        },
        {
          "id": "job-8b9c0d1e-6",
          "title": "CSV出力バッチを検証する",
          "criteria": [
            "検証テストが全件成功する"
          ],
          "status": "canceled"
        }
      ]
    }
  ]
}
```
