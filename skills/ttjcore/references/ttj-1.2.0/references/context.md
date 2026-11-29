# 作業文脈と Handoff

セッション開始、通常の作業継続、担当交代で読む。

- 指定 Ticket の `knowledges[]` が参照する active な Knowledge と、その Ticket に紐づくか宛てられた Handoff を一度に取得する。Knowledge 本体は `Project.knowledges[]` に保管する。
- 親 Task の `knowledges[]` は保管・管理用であり、配下 Ticket の作業文脈へ継承しない。無関係な Ticket の文脈、未採用・置換済みの知識を自動で追加しない。
- 対象が未確定なら Ticket を特定する。既存の作業と文脈を確認し、結果を左右する不足だけを質問する。
- Handoff は `Task.handoffs[]` に保持する。`current_ticket_id`・`current_job_id` で対象、受け手が決まったら同じ Task の `target_ticket_id` を記録する。個別の受領は `received_by_ticket_id` で記録し、宛先があれば一致させる。
- Handoff には文脈・停止位置・注意点を残す。複数の受け渡し待ちを別要素として保持し、他 Ticket の申し送りを上書きしない。旧単数 `handoff` は1件として読み取る。
- 再開条件・結果・成果物・中止理由の正本は `resume`・`depends`・`Run.wait`・`result`・`artifacts`・`cancel_reason`・管理履歴に保存する。Handoff だけに残さない。
- Handoff の閲覧権限を実行権限と同一視せず、無関係な Ticket の並列実行を Handoff によって遮らない。Task 完了時は Handoff を消去し、再利用する知見だけを Knowledge へ選別して保存する。

別 Session への移行は [復旧と引き継ぎ](recovery.md)、再レビューの受け渡しは [レビュー](review.md)、Knowledge の変更は [Knowledge](knowledge.md) を読む。
