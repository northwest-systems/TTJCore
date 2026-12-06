# 復旧と継続

会話の切断、中断、再試行、障害解除で読む。

- 会話や接続の切断だけで Ticket・Job を中止・再作成しない。担当 `Worker`（`Ticket.worker`）を確認し、既存 Ticket の現在 Job、完了済み `result`・`Job.evidence`（`art-*`）・`Job.resume`、参照中の active な `Knowledge`・`Ticket.handoff` を読み直して続ける。
- 計画内の外部結果待ちは `waiting`、明示保留は `paused`、計画外の継続不能課題は `blocked` とする。利用環境や Worker の種類で使い分けない。
- `blocked` に遷移するときは、`Ticket.block` または `Job.block` に停止分類（`ambiguity` 曖昧さ / `defect` 不具合・上限 / `dependency` 前提依存 / `external` 外部要因）を記録し、再開条件を `Job.resume`（前提依存なら `Ticket.depends` も）に残す。
- 以前の `Run` が有効な場合は実状態と照合する。実行中の作業を重複起動せず、停止確認または残存副作用がない安全条件を確認して再開する。
- 同じ計画で回復できる失敗は、旧 `Run` を閉じて（`ended`, `result: "failed"`）同じ未完了 Job に新 `Run` を記録できる。単発の Run 失敗だけで Job・Ticket を完了・中止・ブロックしない。
- 再開条件と証拠は `Ticket.depends`・`Ticket.block`・`Job.block`・`Run.wait`・`Run.result`・`Job.resume`・`Job.evidence`（`art-*`）・管理履歴へ残し、`Ticket.handoff` だけを正本にしない。`paused` の解除後も残る待機・障害を再評価する。
- 作業計画が継続不能になった場合にだけ、理由（`Ticket.reason`）と証拠に基づいて中止を判断する。別 Worker の独立作業や範囲外の修正が必要な場合は、同じ Task の別 Ticket を `refs`（`{ ticket, kind?, note? }`）で関連づけ、別件の不具合・改善提案は `Project.findings[]`（`fnd-*`）に記録する。
- 課題修復 Ticket の完了だけで元 Ticket のブロックを解除せず、正本の解除条件と実際の課題解消を確認した上で `block` を外し状態を遷移させる。

受け手へ渡す文脈は [作業文脈](context.md)、状態更新は [状態と終了](state.md) を読む。
