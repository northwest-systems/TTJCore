# UC-06: 会話切断後の既存作業の継続

作業中に会話や接続が切れた場合も、TTJ の Ticket・Job・完了済みの成果を保持して続ける例。

- セッション情報は TTJWeb などの利用環境が持ち、原則として同じセッションを再開する。必要なセッション引き継ぎも許容する。TTJ は担当 Worker のみを保持する。
- 既存 Ticket の ID から Knowledge・Handoff と正本の結果・成果物・resume を読む。会話が変わったことだけを理由に新 Ticket・Job を起票しない。
- 以前の Run が残る場合は実状態と停止・安全条件を確認し、二重実行しない。確認できた作業位置から同じ未完了 Job を続ける。
- 次の例では、切断前後で Ticket ID と Job ID を変えず、完了済み草稿を作り直さずに照合を続ける。

```json
{
  "protocol": "TTJ/1.2.0",
  "workers": [
    {
      "id": "wkr-01234abcd",
      "name": "担当者"
    }
  ],
  "project": {
    "id": "pj-a1b2c3d4-1",
    "name": "案内の作成",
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
      "task_id": "tsk-e5f6a7b8-1",
      "worker_id": "wkr-01234abcd",
      "objective": "案内を作成して検証する",
      "status": "doing",
      "jobs": [
        {
          "id": "job-1a2b3c4d-1",
          "objective": "案内を作成する",
          "criteria": [
            "草稿が保存されている"
          ],
          "status": "completed",
          "result": "草稿を保存済み",
          "artifacts": [
            "notice.md"
          ]
        },
        {
          "id": "job-1a2b3c4d-2",
          "objective": "案内を原本と照合する",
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
