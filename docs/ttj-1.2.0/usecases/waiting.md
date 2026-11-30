# UC-04: 外部待機（`waiting`）と一時停止（`paused`）の使い分け

### どのような場面か（シナリオ）
Job 実行中に外部システムの応答や承認を待つ計画内待機（`waiting`）と、権限を持つ運用主体が作業を一時保留する（`paused`）シナリオ。`waiting` 中に `paused` へ移行し、その後 `paused` を明示解除した際にどのように状態を再評価するかを示す。

### 規格上のポイント（どの状態・フィールドを使うか）
- **`waiting` と `Run.wait`**：計画に含まれる外部応答・承認・イベント待ちは `status: "waiting"` とする。Job 実行に伴う待機制御情報（`target`, `condition`, `since`, `resume_point`, `timeout`, 解消時 `resolved`）は Job 直下ではなく各 Job 内の **`Run.wait`** に保持する（Run を持たない Task 単位の計画内待機や、`Run.wait` だけでは再開条件が分からない場合は `resume` に記載する）。待機対象や Worker 種別で状態遷移を分岐させてはならない。
- **`paused`（明示的な保留）**：権限を持つ運用主体が一時停止する場合は `status: "paused"` とし、明示解除されるまで一切の実行再開を禁止する。
- **`paused` 解除時の再評価順序**：`waiting`（または `blocked`）の途中で `paused` にした場合も、未解消の `Run.wait` や課題はそのまま保持する。権限を持つ運用主体が `paused` を明示解除した際は、**保留前の状態を無条件に復元せず**、残存する `blocked`・`waiting`・`depends` を先に再評価する。外部応答がまだ未到着なら `paused → waiting` に戻り、待機条件がすべて解消済み（`Run.wait.resolved` 記録済み）なら `paused → doing`（未着手なら `todo`）へ復帰する。

### サンプル JSON パターン

#### パターン 4-A：外部応答待ちの `waiting`（`Run.wait` による待機制御）

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-4",
        "criteria": [
          "本番デプロイと疎通確認が完了している"
        ],
        "status": "waiting",
        "title": "v1.1.0 を本番環境へリリースする"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-4d5e6f7a-1",
      "task_id": "tsk-e5f6a7b8-4",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "本番環境へのデプロイを実施する",
      "status": "waiting",
      "jobs": [
        {
          "id": "job-4d5e6f7a-1",
          "run": true,
          "title": "本番反映スクリプトを実行しヘルスチェックを確認する",
          "criteria": [
            "承認ゲート通過後に本番反映が完了しヘルスチェック200 OKが記録されている"
          ],
          "status": "waiting",
          "runs": [
            {
              "id": "run-4d5e6f7a-1",
              "started": "2026-02-01T12:00:00Z",
              "wait": {
                "target": "change-gate:chg-2026-0201",
                "condition": "変更管理システムで本番反映ウィンドウの承認通知を受領する",
                "since": "2026-02-01T12:03:00Z",
                "resume_point": "step-2-rollout-service",
                "timeout": "2026-02-01T15:00:00Z"
              }
            }
          ]
        }
      ]
    }
  ]
}
```

#### パターン 4-B：明示的な一時停止（`paused`）と未解消 `Run.wait` の保持

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-4",
        "criteria": [
          "本番デプロイと疎通確認が完了している"
        ],
        "status": "paused",
        "resume": "権限を持つ運用主体からリリース凍結解除の指示を受け、かつ変更管理ゲート chg-2026-0201 の承認を確認する",
        "title": "v1.1.0 を本番環境へリリースする"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-4d5e6f7a-1",
      "task_id": "tsk-e5f6a7b8-4",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "本番環境へのデプロイを実施する",
      "status": "paused",
      "resume": "権限を持つ運用主体が保留を解除した後、未解決の承認ゲート待機を再評価する",
      "jobs": [
        {
          "id": "job-4d5e6f7a-1",
          "run": true,
          "title": "本番反映スクリプトを実行しヘルスチェックを確認する",
          "criteria": [
            "承認ゲート通過後に本番反映が完了しヘルスチェック200 OKが記録されている"
          ],
          "status": "paused",
          "resume": "保留解除および change-gate:chg-2026-0201 の承認成立を確認する",
          "runs": [
            {
              "id": "run-4d5e6f7a-1",
              "started": "2026-02-01T12:00:00Z",
              "ended": "2026-02-01T12:10:00Z",
              "result": "interrupted",
              "wait": {
                "target": "change-gate:chg-2026-0201",
                "condition": "変更管理システムで本番反映ウィンドウの承認通知を受領する",
                "since": "2026-02-01T12:03:00Z",
                "resume_point": "step-2-rollout-service",
                "timeout": "2026-02-01T15:00:00Z"
              }
            }
          ]
        }
      ]
    }
  ]
}
```

---
