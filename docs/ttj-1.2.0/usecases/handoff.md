# UC-07: Task 所属の揮発性 Handoff による引き継ぎ

### どのような場面か（シナリオ）
作業途中の文脈・停止位置・注意点を `Task` 内側の揮発性の申し送り配列 `handoffs`（`project.tasks[].handoffs`）に記録して後続の利用者 や他メンバーが状況を把握できるようにし、Task 完了時には揮発性 Handoff を破棄・消去して、今後再利用すべき長期知見だけを `Project.knowledges`（`project.knowledges[]`）へ昇格させるシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **Task 内側の揮発性申し送り一覧**：`Task.handoffs` に複数の申し送りを保持する（`Task` の内側に配置されるため `Handoff.task_id` は持たない）。
- **閲覧権限と実行権限の分離**：Handoff は Task 参照権限を持つ複数の利用者 から閲覧できるが、Handoff を閲覧できることは Ticket の実行権限を意味しない（禁止事項 #11）。
- **正本保存の原則と Task 完了時の揮発・消去**：再開に必須の条件（`resume`, `Run.wait`, `cancel_reason`, `artifacts`）は必ず永続正本側に保存し、Handoff を正式履歴の正本にしてはならない（禁止事項 #15）。Task 完了時に `handoff` スロットを消去しても正式履歴は一切失われず、再利用する恒久知見のみを選別して `Project.knowledges`（`status: "active"`）へ記録する。

### サンプル JSON パターン

担当交代の例では、旧 Ticket の確認済み作業と停止位置を Handoff に残し、新しい担当 Ticket を宛先にする。受け手は、その Ticket 宛ての申し送りと自身の作業に結びつく申し送りを、作業文脈 `context` から読む。

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "ファイルの復旧",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "criteria": [
          "復旧したファイルのチェックサムが一覧の値と一致する"
        ],
        "handoffs": [
          {
            "current_ticket_id": "tkt-c9d0e1f2-1",
            "target_ticket_id": "tkt-c9d0e1f2-2",
            "context": "回復したファイルの一覧を照合済み。",
            "stop_position": "チェックサムの照合前"
          }
        ],
        "title": "バックアップからファイルを復旧する"
      }
    ]
  }
}
```

#### パターン 7-A：作業進行中の Task の揮発性 `handoffs`と永続正本

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-5",
        "criteria": [
          "ベンチマーク計測でP99レイテンシが50ms以下であることが確認されている"
        ],
        "status": "doing",
        "handoffs": [
          {
            "current_ticket_id": "tkt-7a8b9c0d-1",
            "worker_id": "wkr-7c8d9e0f-1",
            "current_job_id": "job-7a8b9c0d-2",
            "context": "TTLを300秒に変更した cache-ttl-v2.yaml を反映済み。現在ベンチマーク計測を実行中。",
            "stop_position": "job-7a8b9c0d-2 のウォームアップ完了後・本計測ステップ",
            "notes": [
              "TTL 600秒ではメモリ使用率が閾値を超えたため300秒を採用した。"
            ],
            "updated": "2026-02-01T15:10:00Z"
          }
        ],
        "title": "認証・検索APIのP99レイテンシを50ms以下に改善する"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-7a8b9c0d-1",
      "task_id": "tsk-e5f6a7b8-5",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "キャッシュTTL設定を調整してP99レイテンシを改善する",
      "status": "doing",
      "artifacts": [
        "configs/cache-ttl-v2.yaml"
      ],
      "jobs": [
        {
          "id": "job-7a8b9c0d-1",
          "run": true,
          "title": "キャッシュTTL設定ファイルを更新する",
          "criteria": [
            "configs/cache-ttl-v2.yaml が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-7a8b9c0d-1",
              "started": "2026-02-01T14:50:00Z",
              "ended": "2026-02-01T15:00:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-7a8b9c0d-2",
          "run": true,
          "title": "ベンチマーク計測を実行しP99レイテンシを確認する",
          "criteria": [
            "ベンチマークレポートでP99 50ms以下が確認されている"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-7a8b9c0d-2",
              "started": "2026-02-01T15:02:00Z"
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 7-B：Task 完了後（揮発性 Handoff 消去後）の永続正本と `Project.knowledges` への知見昇格

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "knowledges": [
      {
        "id": "cache-ttl-guideline",
        "status": "active",
        "content": "APIレスポンスキャッシュの標準TTLは300秒とし、メモリ使用率80%未満を維持する\n\n理由: tsk-e5f6a7b8-5 のベンチマーク検証において、TTL 600秒ではメモリ逼迫が発生し、300秒でP99 38msとメモリ安全域を両立できたため。"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-5",
        "criteria": [
          "ベンチマーク計測でP99レイテンシが50ms以下であることが確認されている"
        ],
        "status": "completed",
        "title": "認証・検索APIのP99レイテンシを50ms以下に改善する"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-7a8b9c0d-1",
      "task_id": "tsk-e5f6a7b8-5",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "キャッシュTTL設定を調整してP99レイテンシを改善する",
      "status": "completed",
      "artifacts": [
        "configs/cache-ttl-v2.yaml",
        "reports/benchmark-20260201.json"
      ],
      "jobs": [
        {
          "id": "job-7a8b9c0d-1",
          "run": true,
          "title": "キャッシュTTL設定ファイルを更新する",
          "criteria": [
            "configs/cache-ttl-v2.yaml が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-7a8b9c0d-1",
              "started": "2026-02-01T14:50:00Z",
              "ended": "2026-02-01T15:00:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-7a8b9c0d-2",
          "run": true,
          "title": "ベンチマーク計測を実行しP99レイテンシを確認する",
          "criteria": [
            "ベンチマークレポートでP99 50ms以下が確認されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-7a8b9c0d-2",
              "started": "2026-02-01T15:02:00Z",
              "ended": "2026-02-01T15:20:00Z",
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
