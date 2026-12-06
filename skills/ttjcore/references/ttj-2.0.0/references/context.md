# 作業文脈と Handoff

セッション開始、通常の作業継続、担当交代で読む。

- 指定 Ticket が参照する active な `Knowledge`（`Ticket.knowledges[]`）の本文と、受け取る側の `Ticket.handoff`（`content`, `updated`）を作業文脈として読む。
- 親 Task の `knowledges[]` は保管・管理用であり、配下 Ticket の作業文脈へ継承しない。無関係な Ticket の文脈や `replaced`（置換済み）の知識・成果物を自動で追加しない。
- 対象が未確定なら Ticket を特定する。既存の作業と文脈を確認し、結果を左右する不足だけを質問する。
- `Handoff` は ID を持たず、受け取る側の `Ticket.handoff` に単一オブジェクト（`{ content, updated }`）として保持する。前 Ticket との関連は `Ticket.refs`（`{ ticket, kind?, note? }`）で表す。
- `Ticket.handoff.content` には現在の文脈・停止位置・注意点・把握している障害を簡潔にまとめる。他 Ticket の `handoff` を上書きしない。
- 再開位置・依存・待機・結果・納品物・証拠・中止理由の正本は `Job.resume`・`Ticket.depends`・`Run.wait`・`result`・`Task.artifacts`・`Job.evidence`・`Ticket.reason`・管理履歴に保存する。`Ticket.handoff` だけに残さない。
- `Ticket.handoff` の閲覧権限を実行権限と同一視せず、別 Ticket に `handoff` が残っていても無関係な Ticket の並列実行を遮らない。
- 受け取り作業や Task の完了時には揮発性の `Ticket.handoff` を消去（省略）し、再利用する知見は `Knowledge`（`knw-*`）、成果物は `Artifact`（`art-*`）、別件の課題・提案は `Finding`（`fnd-*`）として `Project` 配下に残す。

担当外 Worker への移行は [復旧と引き継ぎ](recovery.md)、長期資産の更新は [長期資産（Knowledge・Artifact・Finding）](knowledge.md) を読む。
