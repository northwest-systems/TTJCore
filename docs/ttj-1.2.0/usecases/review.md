# UC-09: レビュー結果の受領と指摘対応

レビューは TTJ を利用する運用例であり、TTJ 固有のエンティティや状態ではない。専用の API・フィールド・回数制限・別セッション強制は設けない。

- 依頼と結果受領を通常の Job として計画し、レビュー観点と「判定・根拠が保存された」という完了条件を criteria に記載する。
- 判定は Job.result、指摘や証拠は artifacts に記録する。changes_requested でも、結果受領の criteria を満たせばその Job は completed にできる。
- 元の計画に含まれる修正・検証は未完了 Job で続ける。範囲外の作業や別 Worker の独立作業が必要な場合だけ、同じ Task の別 Ticket を使い、refs で関連づける。
- 次の確認点や作業位置は通常の Handoff の context・notes に残す。PR 番号や指摘対応表のために新しい構造化フィールドを増やさない。
- 再確認も通常の作業として扱い、既存の計画内で継続できる場合は同じ Ticket を使う。

### 通常の Ticket・Job を使った記録例

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-8",
        "criteria": [
          "規約文書が作成され、レビュアーの承認（approved）を得ている"
        ],
        "status": "doing",
        "title": "APIセキュリティ運用規約を策定し承認を得る"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-9c0d1e2f-1",
      "task_id": "tsk-e5f6a7b8-8",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "セキュリティ運用規約の初稿を作成する",
      "status": "completed",
      "artifacts": [
        "docs/security-policy-v1.md"
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-1",
          "run": true,
          "title": "セキュリティ運用規約の初稿を執筆する",
          "criteria": [
            "docs/security-policy-v1.md が作成されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-9c0d1e2f-1",
              "started": "2026-02-01T15:30:00Z",
              "ended": "2026-02-01T16:15:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-9c0d1e2f-2",
      "task_id": "tsk-e5f6a7b8-8",
      "worker_id": "wkr-7c8d9e0f-2",
      "title": "セキュリティ運用規約の初稿をレビューする",
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-1"
      ],
      "refs": [
        {
          "ticket_id": "tkt-9c0d1e2f-1",
          "kind": "related",
          "note": "初稿 docs/security-policy-v1.md をレビュー"
        }
      ],
      "artifacts": [
        "reviews/security-policy-review-01.md"
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-2",
          "run": true,
          "title": "初稿の記載漏れと基準適合性を検証し判定を記録する",
          "criteria": [
            "レビュー結果と判定（approved または changes_requested）が記録されている"
          ],
          "status": "completed",
          "result": "changes_requested",
          "artifacts": [
            "reviews/security-policy-review-01.md"
          ],
          "runs": [
            {
              "id": "run-9c0d1e2f-2",
              "started": "2026-02-01T16:30:00Z",
              "ended": "2026-02-01T16:45:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-9c0d1e2f-3",
      "task_id": "tsk-e5f6a7b8-8",
      "worker_id": "wkr-7c8d9e0f-1",
      "title": "レビュー指摘に基づき鍵ローテーション手順を追記・検証する",
      "exclusions": [
        "承認済みのアクセス制御節（第1〜3章）の要件変更は行わない",
        "本番ゲートウェイの実運用鍵のローテーション実行は行わない"
      ],
      "status": "doing",
      "depends": [
        "tkt-9c0d1e2f-2"
      ],
      "refs": [
        {
          "ticket_id": "tkt-9c0d1e2f-1",
          "kind": "fixes",
          "note": "初稿 docs/security-policy-v1.md をベースに改訂"
        },
        {
          "ticket_id": "tkt-9c0d1e2f-2",
          "kind": "derived_from",
          "note": "changes_requested の指摘事項（鍵ローテーション手順の不足）を反映"
        }
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-3",
          "run": true,
          "title": "緊急時の鍵ローテーション手順節を追記する",
          "criteria": [
            "docs/security-policy-v2.md に鍵ローテーション手順が明記されている"
          ],
          "status": "doing",
          "runs": [
            {
              "id": "run-9c0d1e2f-3",
              "started": "2026-02-01T17:00:00Z"
            }
          ]
        },
        {
          "id": "job-9c0d1e2f-4",
          "title": "全チェックリスト項目との整合を確認する",
          "criteria": [
            "チェックリスト全項目との照合が完了している"
          ],
          "status": "todo"
        }
      ]
    }
  ]
}
```

- [例] 次は別 Worker（`wkr-7c8d9e0f-2`）が担当するレビュー Ticket 内のレビュー Job が、差し戻し判定で完了した例。`status`（完了）と `result`（差し戻し）を分離して表現する。

```json
{
  "protocol": "TTJ/1.2.0",
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-2",
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-7c8d9e0f-2",
      "title": "案内文の初稿をレビューする",
      "status": "completed",
      "jobs": [
        {
          "id": "job-1a2b3c4d-3",
          "run": true,
          "title": "案内文の記載内容を確認しレビュー結果を返す",
          "criteria": [
            "元の開催情報との照合結果と判定が記録されている"
          ],
          "status": "completed",
          "result": "changes_requested",
          "artifacts": [
            "review-notes/invitation-rev1.md"
          ],
          "runs": [
            {
              "id": "run-5e6f7a8b-3",
              "started": "2026-01-01T02:00:00Z",
              "ended": "2026-01-01T02:15:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```

