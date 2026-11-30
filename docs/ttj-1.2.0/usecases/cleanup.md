# UC-10: Task 完了後の整理（Ticket 肥大化対策）

### どのような場面か（シナリオ）
作成・レビュー差し戻し・修正・再レビューを経て複数の Ticket が作られた長寿命 `Task` が目標を達成して完了する際、終了済み旧 Ticket のアーカイブ・折りたたみ、揮発性 Handoff の消去、および Task 完了判定を行ってクリーンな終了状態にするシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **終了済み旧 Ticket の即時アーカイブ・折りたたみ**：各 Ticket は終了（`completed` / `canceled`）時点で成果（`artifacts`）・結果（`result`）・中止理由（`cancel_reason`）を永続化する。次 Ticket が未作成でも終了済み Ticket は即座にアーカイブ・折りたたみ可能とする（[規格本文](../specification.md) 第4節・第6節）。チケット単位でファイルを分割している場合は、終了済み Ticket ファイルをアーカイブ移動し、Task 側のファイルには `project.tasks[]` と昇格した `project.knowledges[]` のみをクリーンに保持できる。
- **Ticket 肥大化対策と Task 完了判定**：
  - `refs`（`fixes`, `derived_from`, `rerun_of`, `related`）によって「初稿 → 差し戻しレビュー → 修正 → 承認レビュー」の系列を構造化し、終了済み旧 Ticket を折りたたんで管理負荷を抑える。
  - **完了 Ticket 数だけで Task の達成率や完了を決めてはならない**（[規格本文](../specification.md) 第2節・第6節）。`task_id` で紐づく全 Ticket が終端状態であり、差し戻しや中止で未達だった必須範囲が後続 Ticket で解決され、`Task.criteria` をすべて満たしていることを確認して `Task.status: "completed"` とする。
- **揮発性 Handoff の消去と長期知識の分離**：Task 完了時には全 Run が終了確定済みとなり、Task 内の揮発性 `handoff` スロットは長期記憶として残さず消去（省略）する。将来再利用する恒久知見のみを `Project.knowledges`（`status: "active"`、旧知識の置換時は旧記録を `"supersed"` にして `supersedes` で参照）に昇格させて保持する。

### サンプル JSON パターン

```json
{
  "protocol": "TTJ/1.2.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "knowledges": [
      {
        "id": "security-policy-v0-rule",
        "status": "supersed",
        "content": "署名鍵のローテーションは日次バッチで一括反映する\n\n理由: 初期設計時の暫定運用ルールとして採用していた。"
      },
      {
        "id": "security-policy-immediate-key-rotation",
        "status": "active",
        "content": "緊急時の署名鍵ローテーションは即時配信リストへ反映し5分以内に全ゲートウェイへ伝播させる\n\n理由: tsk-e5f6a7b8-8 のレビューおよび改訂で合意された新基準。",
        "supersedes": "security-policy-v0-rule"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-8",
        "criteria": [
          "規約文書が作成され、レビュアーの承認（approved）を得ている"
        ],
        "status": "completed",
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
          "note": "初稿レビュー（changes_requested で終了・アーカイブ済み）"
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
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-2"
      ],
      "refs": [
        {
          "ticket_id": "tkt-9c0d1e2f-1",
          "kind": "fixes",
          "note": "初稿を改訂し v2 を作成"
        },
        {
          "ticket_id": "tkt-9c0d1e2f-2",
          "kind": "derived_from",
          "note": "差し戻し指摘をすべて解消"
        }
      ],
      "artifacts": [
        "docs/security-policy-v2.md"
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-3",
          "run": true,
          "title": "緊急時の鍵ローテーション手順節を追記する",
          "criteria": [
            "docs/security-policy-v2.md に鍵ローテーション手順が明記されている"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-9c0d1e2f-3",
              "started": "2026-02-01T17:00:00Z",
              "ended": "2026-02-01T17:15:00Z",
              "result": "succeeded"
            }
          ]
        },
        {
          "id": "job-9c0d1e2f-4",
          "run": true,
          "title": "全チェックリスト項目との整合を確認する",
          "criteria": [
            "チェックリスト全項目との照合が完了している"
          ],
          "status": "completed",
          "result": "passed",
          "runs": [
            {
              "id": "run-9c0d1e2f-4",
              "started": "2026-02-01T17:16:00Z",
              "ended": "2026-02-01T17:25:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    },
    {
      "id": "tkt-9c0d1e2f-4",
      "task_id": "tsk-e5f6a7b8-8",
      "worker_id": "wkr-7c8d9e0f-2",
      "title": "改訂版セキュリティ運用規約の最終承認レビューを行う",
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-3"
      ],
      "refs": [
        {
          "ticket_id": "tkt-9c0d1e2f-3",
          "kind": "related",
          "note": "改訂版 docs/security-policy-v2.md を最終確認し approved"
        }
      ],
      "artifacts": [
        "reviews/security-policy-review-02.md"
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-5",
          "run": true,
          "title": "改訂版規約を最終確認し承認判定を記録する",
          "criteria": [
            "指摘事項解消が確認され approved 判定が記録されている"
          ],
          "status": "completed",
          "result": "approved",
          "artifacts": [
            "reviews/security-policy-review-02.md"
          ],
          "runs": [
            {
              "id": "run-9c0d1e2f-5",
              "started": "2026-02-01T17:30:00Z",
              "ended": "2026-02-01T17:40:00Z",
              "result": "succeeded"
            }
          ]
        }
      ]
    }
  ]
}
```
