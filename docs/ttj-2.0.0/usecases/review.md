# UC-09: レビュー結果の受領・Finding 記録と指摘対応

レビューは TTJ を利用する運用例であり、TTJ 固有のエンティティや状態ではない。専用の API・状態値・回数制限・別セッション強制は設けない。

- 依頼と結果受領を通常の Job として計画し、レビュー観点と「判定・根拠が保存された」という完了条件を `criteria` に記載する。
- 判定は `Job.result`、レビュー記録などの根拠は `Project.artifacts[]`（`art-*`、`kind: "report"` 等）に登録して `Job.evidence` で参照する。`changes_requested` でも、結果受領と記録の `criteria` を満たせばその Job は `completed` にできる。
- 元の計画に含まれる修正・検証は未完了 Job で続ける。範囲外の作業や別 Worker の独立作業が必要な場合だけ、同じ Task の別 Ticket を使い、`refs`（`{ ticket, kind?, note? }`）で関連づける。
- 次の確認点や作業位置は受け取る側の `Ticket.handoff`（`{ content, updated }`）と `Job.resume` に残す。PR 番号や指摘対応表のために専用フィールドを増やさず、PR やレビュー記録も `Artifact` として扱う。
- レビュー中に見つかった「別件の課題」や「将来の改善提案」は、`Project.findings[]`（`fnd-*`, `kind: "issue" | "proposal"`）に記録して捨てずに残す。
- 再確認も通常の作業として扱い、既存の計画内で継続できる場合は同じ Ticket を使う。

### 通常の Ticket・Job・Artifact・Finding を使った記録例

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "artifacts": [
      {
        "id": "art-9c0d1e2f-1",
        "title": "セキュリティ運用規約 初稿 v1",
        "kind": "file",
        "uri": "docs/security-policy-v1.md",
        "summary": "APIセキュリティ運用規約の初稿ドキュメント",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-1",
        "status": "active"
      },
      {
        "id": "art-9c0d1e2f-2",
        "title": "初稿レビュー指摘レポート",
        "kind": "report",
        "uri": "reviews/security-policy-review-01.md",
        "summary": "緊急時鍵ローテーション手順の不足を指摘したレビュー結果（changes_requested）",
        "task": "tsk-e5f6a7b8-8",
        "job": "job-9c0d1e2f-2",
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
        "status": "open",
        "tickets": [
          "tkt-9c0d1e2f-2"
        ],
        "count": 1
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-8",
        "title": "APIセキュリティ運用規約を策定し承認を得る",
        "criteria": [
          "規約文書が作成され、レビュアーの承認（approved）を得ている"
        ],
        "status": "doing"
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
          "note": "初稿 docs/security-policy-v1.md をレビュー"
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
          "ticket": "tkt-9c0d1e2f-1",
          "kind": "fixes",
          "note": "初稿 docs/security-policy-v1.md をベースに改訂"
        },
        {
          "ticket": "tkt-9c0d1e2f-2",
          "kind": "derived_from",
          "note": "changes_requested の指摘事項（鍵ローテーション手順の不足）を反映"
        }
      ],
      "handoff": {
        "content": "reviews/security-policy-review-01.md の指摘1件（緊急時の鍵ローテーション手順）を docs/security-policy-v2.md に追記し、第1〜3章は変更しないこと。",
        "updated": "2026-02-01T16:50:00Z"
      },
      "jobs": [
        {
          "id": "job-9c0d1e2f-3",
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

次も別 Worker（`wkr-7c8d9e0f2`）が担当するレビュー Ticket 内のレビュー Job が、差し戻し判定で完了した最小例。`status`（完了）と `result`（差し戻し）を分離し、レビュー記録は `Artifact`（`art-1a2b3c4d-3`）として `evidence` に紐づける。

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "案内の作成",
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "案内文を用意する",
        "criteria": ["開催情報と申込先が確定情報と一致する"]
      }
    ],
    "artifacts": [
      {
        "id": "art-1a2b3c4d-3",
        "title": "案内文初稿レビューメモ",
        "kind": "report",
        "uri": "review-notes/invitation-rev1.md",
        "summary": "開催情報の照合結果と差し戻し指摘事項のメモ",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-3",
        "status": "active"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-2",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f2",
      "title": "案内文の初稿をレビューする",
      "status": "completed",
      "jobs": [
        {
          "id": "job-1a2b3c4d-3",
          "title": "案内文の記載内容を確認しレビュー結果を返す",
          "criteria": [
            "元の開催情報との照合結果と判定が記録されている"
          ],
          "status": "completed",
          "result": "changes_requested",
          "evidence": [
            "art-1a2b3c4d-3"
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
