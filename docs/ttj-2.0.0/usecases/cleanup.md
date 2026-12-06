# UC-10: Task 完了後の整理（Ticket 肥大化対策と世代更新）

### どのような場面か（シナリオ）
作成・レビュー差し戻し・修正・再レビューを経て複数の Ticket が作られた長寿命 `Task` が目標を達成して完了する際、終了済み旧 Ticket のアーカイブ・折りたたみ、揮発性 `Ticket.handoff` の消去、`Artifact`・`Knowledge` の `active` / `replaced` + `prev` による世代整理、`Finding` のトリアージ状態更新、および Task 完了判定を行ってクリーンな終了状態にするシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **終了済み旧 Ticket の即時アーカイブ・折りたたみ**：各 Ticket は終了（`completed` / `canceled`）時点で結果（`result`）・中止理由（`reason`）・証拠（`Job.evidence`）を永続化する。次 Ticket が未作成でも終了済み Ticket は即座にアーカイブ・折りたたみ可能とする。チケット単位でファイルを分割している場合は、終了済み Ticket ファイルをアーカイブ移動し、Task 側のファイルには `project.tasks[]` と長期資産3本柱（`project.knowledges[]`, `project.artifacts[]`, `project.findings[]`）をクリーンに保持できる。
- **Ticket 肥大化対策と Task 完了判定**：
  - `refs`（`ticket` と任意の `kind`: `fixes`, `derived_from`, `rerun_of`, `related`）によって「初稿 → 差し戻しレビュー → 修正 → 承認レビュー」の系列を構造化し、終了済み旧 Ticket を折りたたんで管理負荷を抑える。
  - **完了 Ticket 数だけで Task の達成率や完了を決めてはならない**。`task` で紐づく全 Ticket が終端状態であり、差し戻しや中止で未達だった必須範囲が後続 Ticket で解決され、`Task.criteria` と正式納品物（`Task.artifacts`）をすべて満たしていることを確認して `Task.status: "completed"` とする。
- **揮発性 `Ticket.handoff` の消去と長期資産の世代管理（`active` / `replaced` と `prev`）**：
  - 完了時には全 Run が終了確定済みとなり、各 Ticket 上の揮発性 `handoff` スロットは長期記憶として残さず消去（省略）する。
  - 将来再利用する恒久知見は `Project.knowledges[]`（`knw-*`）、作成した成果物は `Project.artifacts[]`（`art-*`）に保持する。改訂が発生した場合は新版を `status: "active"`、旧版を `status: "replaced"` とし、新版の `prev` で直前の旧版 ID を指す（`Task.artifacts` には最終版 `art-9c0d1e2f-3` を参照させる）。
  - レビュー等で記録した `Project.findings[]`（`fnd-*`）も Task 完了後に消去せず、`deferred`（保留理由 `reason` 付き）や `resolved` 等の状態で Project 配下に永続保管する。

### サンプル JSON パターン

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "knowledges": [
      {
        "id": "knw-9c0d1e2f-1",
        "status": "replaced",
        "content": "署名鍵のローテーションは日次バッチで一括反映する\n\n理由: 初期設計時の暫定運用ルールとして採用していた。"
      },
      {
        "id": "knw-9c0d1e2f-2",
        "status": "active",
        "prev": "knw-9c0d1e2f-1",
        "content": "緊急時の署名鍵ローテーションは即時配信リストへ反映し5分以内に全ゲートウェイへ伝播させる\n\n理由: tsk-e5f6a7b8-8 のレビューおよび改訂で合意された新基準。"
      }
    ],
    "artifacts": [
      {
        "id": "art-9c0d1e2f-1",
        "title": "セキュリティ運用規約 初稿 v1",
        "kind": "file",
        "uri": "docs/security-policy-v1.md",
        "summary": "APIセキュリティ運用規約の初稿ドキュメント",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-1",
        "status": "replaced"
      },
      {
        "id": "art-9c0d1e2f-2",
        "title": "初稿レビュー指摘レポート",
        "kind": "report",
        "uri": "reviews/security-policy-review-01.md",
        "summary": "鍵ローテーション手順不足の差し戻しレビュー記録",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-2",
        "status": "active"
      },
      {
        "id": "art-9c0d1e2f-3",
        "title": "セキュリティ運用規約 改訂版 v2",
        "kind": "file",
        "uri": "docs/security-policy-v2.md",
        "summary": "緊急時鍵ローテーション手順を追記しチェックリスト整合を確認した最終承認版",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-3",
        "prev": "art-9c0d1e2f-1",
        "status": "active"
      },
      {
        "id": "art-9c0d1e2f-4",
        "title": "改訂版最終承認レビューレポート",
        "kind": "report",
        "uri": "reviews/security-policy-review-02.md",
        "summary": "改訂版 v2 の指摘解消を確認した承認レポート（approved）",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-5",
        "status": "active"
      }
    ],
    "findings": [
      {
        "id": "fnd-9c0d1e2f-1",
        "project": "pj-a1b2c3d4-1",
        "kind": "proposal",
        "summary": "ゲートウェイ設定ファイルの自動バリデーションを CI に追加する提案",
        "detail": "レビュー中に既存ゲートウェイ設定テンプレートに手動編集ミスが起きやすい箇所が見つかったため、別件としてCI検証を提案する。",
        "paths": [
          "configs/gateway/"
        ],
        "fingerprint": "proposal:gateway-config-ci-lint",
        "status": "deferred",
        "tickets": [
          "tkt-9c0d1e2f-2"
        ],
        "count": 1,
        "reason": "セキュリティ運用規約の策定範囲外のため、次期CI改善タスクで対応する。"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-8",
        "title": "APIセキュリティ運用規約を策定し承認を得る",
        "criteria": [
          "規約文書が作成され、レビュアーの承認（approved）を得ている"
        ],
        "knowledges": [
          "knw-9c0d1e2f-2"
        ],
        "status": "completed",
        "artifacts": [
          "art-9c0d1e2f-3",
          "art-9c0d1e2f-4"
        ]
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-9c0d1e2f-1",
      "task": "tsk-e5f6a7b8-8",
      "worker": "wkr-7c8d9e0f1",
      "title": "セキュリティ運用規約の初稿を作成する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-9c0d1e2f-1",
          "title": "セキュリティ運用規約の初稿を執筆する",
          "criteria": [
            "docs/security-policy-v1.md が作成されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-9c0d1e2f-1"
          ],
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
      "task": "tsk-e5f6a7b8-8",
      "worker": "wkr-7c8d9e0f2",
      "title": "セキュリティ運用規約の初稿をレビューする",
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-1"
      ],
      "refs": [
        {
          "ticket": "tkt-9c0d1e2f-1",
          "kind": "related",
          "note": "初稿レビュー（changes_requested で終了・アーカイブ済み）"
        }
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-2",
          "title": "初稿の記載漏れと基準適合性を検証し判定を記録する",
          "criteria": [
            "レビュー結果と判定（approved または changes_requested）が記録されている"
          ],
          "status": "completed",
          "result": "changes_requested",
          "evidence": [
            "art-9c0d1e2f-2"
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
      "task": "tsk-e5f6a7b8-8",
      "worker": "wkr-7c8d9e0f1",
      "title": "レビュー指摘に基づき鍵ローテーション手順を追記・検証する",
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-2"
      ],
      "refs": [
        {
          "ticket": "tkt-9c0d1e2f-1",
          "kind": "fixes",
          "note": "初稿を改訂し v2 を作成"
        },
        {
          "ticket": "tkt-9c0d1e2f-2",
          "kind": "derived_from",
          "note": "差し戻し指摘をすべて解消"
        }
      ],
      "knowledges": [
        "knw-9c0d1e2f-2"
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-3",
          "title": "緊急時の鍵ローテーション手順節を追記する",
          "criteria": [
            "docs/security-policy-v2.md に鍵ローテーション手順が明記されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-9c0d1e2f-3"
          ],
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
      "task": "tsk-e5f6a7b8-8",
      "worker": "wkr-7c8d9e0f2",
      "title": "改訂版セキュリティ運用規約の最終承認レビューを行う",
      "status": "completed",
      "depends": [
        "tkt-9c0d1e2f-3"
      ],
      "refs": [
        {
          "ticket": "tkt-9c0d1e2f-3",
          "kind": "related",
          "note": "改訂版 docs/security-policy-v2.md を最終確認し approved"
        }
      ],
      "jobs": [
        {
          "id": "job-9c0d1e2f-5",
          "title": "改訂版規約を最終確認し承認判定を記録する",
          "criteria": [
            "指摘事項解消が確認され approved 判定が記録されている"
          ],
          "status": "completed",
          "result": "approved",
          "evidence": [
            "art-9c0d1e2f-4"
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
