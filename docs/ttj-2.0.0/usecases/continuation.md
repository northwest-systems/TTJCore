# UC-06: 会話切断後の既存作業の継続

作業中に会話や接続が切れた場合も、TTJ の Ticket・Job・完了済み Artifact・`Job.resume`・`Ticket.handoff` を保持して続ける例。

- 担当 Worker は、作業が継続可能なら同じ Ticket と未完了 Job を使って再開する。
- 既存 Ticket の ID から作業文脈（参照中の active な `Knowledge` と `Ticket.handoff`）および正本の結果・`evidence`（`Artifact` ID）・`Job.resume` を読む。会話が変わったことだけを理由に新 Ticket・Job を起票しない。
- 以前の Run が残る場合は実状態と停止・安全条件を確認し、二重実行しない。確認できた作業位置から同じ未完了 Job を続ける。
- 次の例では、切断前後で Ticket ID と Job ID を変えず、完了済み草稿（`art-1a2b3c4d-1`）を作り直さずに照合を続ける。

```json
{
  "protocol": "TTJ/2.0.0",
  "workers": [
    {
      "id": "wkr-01234abcd",
      "name": "担当者"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "案内の作成",
    "artifacts": [
      {
        "id": "art-1a2b3c4d-1",
        "title": "案内文ドラフト",
        "kind": "file",
        "uri": "notice.md",
        "summary": "日時・会場・申込方法をまとめた案内文の初稿",
        "task": "tsk-e5f6a7b8-1",
        "job": "job-1a2b3c4d-1",
        "status": "active"
      }
    ],
    "tasks": [
      {
        "id": "tsk-e5f6a7b8-1",
        "title": "案内を確定する",
        "criteria": [
          "必要事項が原本と一致する"
        ],
        "status": "doing"
      }
    ]
  },
  "tickets": [
    {
      "id": "tkt-c9d0e1f2-1",
      "task": "tsk-e5f6a7b8-1",
      "worker": "wkr-01234abcd",
      "title": "案内を作成して検証する",
      "status": "doing",
      "handoff": {
        "content": "job-1a2b3c4d-1 の草稿（notice.md）は保存済み。job-1a2b3c4d-2 で日時のみ照合を終えたところで切断されたため、会場表記から照合を続ける。",
        "updated": "2026-02-01T10:15:00Z"
      },
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "title": "案内を作成する",
          "criteria": [
            "草稿が保存されている"
          ],
          "status": "completed",
          "result": "passed",
          "evidence": [
            "art-1a2b3c4d-1"
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "title": "案内を原本と照合する",
          "criteria": [
            "必要事項が原本と一致する"
          ],
          "status": "doing",
          "resume": "notice.md の会場表記から照合を続ける"
        }
      ]
    }
  ]
}
```
