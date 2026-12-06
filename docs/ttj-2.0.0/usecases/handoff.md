# UC-07: `Ticket.handoff` による引き継ぎと長期資産への昇格

### どのような場面か（シナリオ）
作業途中の文脈・停止位置・注意点を、受け取る `Ticket` に付属する揮発性オブジェクト `Ticket.handoff`（`content`, `updated`、ID なし）に記録して後続担当者が状況を把握できるようにし、作業完了時には揮発性 `handoff` を消去して、今後再利用すべき長期知見・正式納品物・別件提案を `Project` 配下の長期資産3本柱（`Knowledge` `knw-*`・`Artifact` `art-*`・`Finding` `fnd-*`）として残すシナリオ。

### 規格上のポイント（どの状態・フィールドを使うか）
- **受け取る Ticket に置く ID なしの `Ticket.handoff`**：TTJ 2.0.0 では `Handoff` を `Task` ではなく**引き継ぎを受け取る `Ticket` の `handoff` フィールド**に単一オブジェクト（`{ content, updated }`）として配置する。前 Ticket との関連は `Ticket.refs`（例：`kind: "derived_from"` や `"related"`）で表す。
- **閲覧権限と実行権限の分離**：`Ticket.handoff` を閲覧できることは別の Ticket の実行権限を意味せず、また他 Ticket に `handoff` が残っていても無関係な独立 Ticket の並列実行を遮ってはならない。
- **正本保存の原則と完了時の消去・昇格**：再開位置（`Job.resume`）、待機情報（`Run.wait`）、中止理由（`Ticket.reason`）、成果物実体（`Project.artifacts[]` と `Task.artifacts` / `Job.evidence`）は必ず永続正本側に保存し、`handoff` のみに依存しない。受け取り側 Ticket や Task の完了時に揮発性 `handoff` を消去（省略）しても正式履歴は一切失われず、再利用する恒久知見を `Project.knowledges[]`（`knw-*`, `status: "active"`）、別件の改善提案を `Project.findings[]`（`fnd-*`, `kind: "proposal"`）へ残す。

### サンプル JSON パターン

#### 例：別 Ticket への担当交代（`tkt-c9d0e1f2-1` → `tkt-c9d0e1f2-2`）

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "ファイルの復旧",
    "artifacts": [
      {
        "id": "art-c9d0e1f2-1",
        "title": "復旧対象ファイル一覧表",
        "kind": "file",
        "uri": "recovery/file-list.csv",
        "summary": "バックアップから展開した復旧対象ファイルの一覧",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-c9d0e1f2-1",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "バックアップからファイルを復旧する",
        "criteria": [
          "復旧したファイルのチェックサムが一覧の値と一致する"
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
      "title": "バックアップからファイルを展開し一覧を作成する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-c9d0e1f2-1",
          "title": "バックアップアーカイブを展開して一覧と照合する",
          "criteria": [
            "回復したファイル一覧が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-c9d0e1f2-1"
          ]
        }
      ]
    },
    {
      "id": "tkt-c9d0e1f2-2",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-7c8d9e0f2",
      "title": "復旧ファイルのチェックサムを照合する",
      "status": "todo",
      "depends": [
        "tkt-c9d0e1f2-1"
      ],
      "refs": [
        {
          "ticket": "tkt-c9d0e1f2-1",
          "kind": "derived_from",
          "note": "展開済みファイル一覧の引き継ぎ"
        }
      ],
      "handoff": {
        "content": "前段の tkt-c9d0e1f2-1 で回復ファイル一覧（recovery/file-list.csv）を照合済み。チェックサムの照合前から作業を開始する。",
        "updated": "2026-02-01T14:00:00Z"
      },
      "jobs": [
        {
          "id": "job-c9d0e1f2-2",
          "title": "SHA-256 チェックサムを照合して結果を記録する",
          "criteria": [
            "全ファイルのチェックサム一致が確認されている"
          ],
          "status": "todo",
          "resume": "チェックサムの照合前（recovery/file-list.csv の先頭行から）"
        }
      ]
    }
  ]
}
```

#### パターン 7-A：作業進行中の `Ticket.handoff` と永続正本

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "artifacts": [
      {
        "id": "art-7a8b9c0d-1",
        "title": "キャッシュTTL設定ファイル v2",
        "kind": "file",
        "uri": "configs/cache-ttl-v2.yaml",
        "summary": "キャッシュTTLを300秒へ調整した設定ファイル",
        "task": "tsk-e5f6a7b8-5",
        "job": "job-7a8b9c0d-1",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-5",
        "title": "認証・検索APIのP99レイテンシを50ms以下に改善する",
        "criteria": [
          "ベンチマーク計測でP99レイテンシが50ms以下であることが確認されている"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-7a8b9c0d-1",
      "task": "tsk-e5f6a7b8-5",
      "worker": "wkr-7c8d9e0f1",
      "title": "キャッシュTTL設定を調整してP99レイテンシを改善する",
      "status": "doing",
      "handoff": {
        "content": "TTLを300秒に変更した configs/cache-ttl-v2.yaml を反映済み。現在ベンチマーク計測を実行中。注意点: TTL 600秒ではメモリ使用率が閾値を超えたため300秒を採用した。",
        "updated": "2026-02-01T15:10:00Z"
      },
      "jobs": [
        {
          "id": "job-7a8b9c0d-1",
          "title": "キャッシュTTL設定ファイルを更新する",
          "criteria": [
            "configs/cache-ttl-v2.yaml が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-7a8b9c0d-1"
          ],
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
          "title": "ベンチマーク計測を実行しP99レイテンシを確認する",
          "criteria": [
            "ベンチマークレポートでP99 50ms以下が確認されている"
          ],
          "status": "doing",
          "resume": "job-7a8b9c0d-2 のウォームアップ完了後・本計測ステップ",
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

#### パターン 7-B：Task 完了後（揮発性 `handoff` 消去後）の永続正本と `Knowledge`・`Artifact`・`Finding` への昇格

```json
{
  "protocol": "TTJ/2.0.0",
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "API基盤開発",
    "knowledges": [
      {
        "id": "knw-7a8b9c0d-1",
        "status": "active",
        "content": "APIレスポンスキャッシュの標準TTLは300秒とし、メモリ使用率80%未満を維持する\n\n理由: tsk-e5f6a7b8-5 のベンチマーク検証において、TTL 600秒ではメモリ逼迫が発生し、300秒でP99 38msとメモリ安全域を両立できたため。"
      }
    ],
    "artifacts": [
      {
        "id": "art-7a8b9c0d-1",
        "title": "キャッシュTTL設定ファイル v2",
        "kind": "file",
        "uri": "configs/cache-ttl-v2.yaml",
        "summary": "キャッシュTTLを300秒へ調整した設定ファイル",
        "task": "tsk-e5f6a7b8-5",
        "job": "job-7a8b9c0d-1",
        "status": "active"
      },
      {
        "id": "art-7a8b9c0d-2",
        "title": "レイテンシ・メモリベンチマーク計測レポート",
        "kind": "report",
        "uri": "reports/benchmark-20260201.json",
        "summary": "TTL 300秒設定でP99 38ms・メモリ使用率72%を確認した計測結果",
        "task": "tsk-e5f6a7b8-5",
        "job": "job-7a8b9c0d-2",
        "status": "active"
      }
    ],
    "findings": [
      {
        "id": "fnd-7a8b9c0d-1",
        "project": "pj-a1b2c3d4-1",
        "kind": "proposal",
        "summary": "キャッシュヒット率の定期監視アラートをダッシュボードに追加する提案",
        "detail": "TTL調整後の挙動を継続観測するため、90%未満での警告閾値設定を提案する。",
        "paths": [
          "configs/cache-ttl-v2.yaml"
        ],
        "fingerprint": "proposal:cache-hit-rate-alert",
        "status": "open",
        "tickets": [
          "tkt-7a8b9c0d-1"
        ],
        "count": 1
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-5",
        "title": "認証・検索APIのP99レイテンシを50ms以下に改善する",
        "criteria": [
          "ベンチマーク計測でP99レイテンシが50ms以下であることが確認されている"
        ],
        "status": "completed",
        "artifacts": [
          "art-7a8b9c0d-1",
          "art-7a8b9c0d-2"
        ]
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-7a8b9c0d-1",
      "task": "tsk-e5f6a7b8-5",
      "worker": "wkr-7c8d9e0f1",
      "title": "キャッシュTTL設定を調整してP99レイテンシを改善する",
      "status": "completed",
      "jobs": [
        {
          "id": "job-7a8b9c0d-1",
          "title": "キャッシュTTL設定ファイルを更新する",
          "criteria": [
            "configs/cache-ttl-v2.yaml が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-7a8b9c0d-1"
          ],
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
          "title": "ベンチマーク計測を実行しP99レイテンシを確認する",
          "criteria": [
            "ベンチマークレポートでP99 50ms以下が確認されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-7a8b9c0d-2"
          ],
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
