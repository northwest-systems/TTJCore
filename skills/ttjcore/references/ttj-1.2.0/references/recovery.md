# 復旧と引き継ぎ

中断、再試行、障害解除、Session の再開不能で読む。

- 計画内の外部結果待ちは waiting、明示保留は paused、計画外の継続不能課題は blocked とする。Worker や待機対象の実装種類で使い分けない。
- 再開・障害解除・停止・再試行の条件と証拠は depends・Run.wait・Run.result・cancel_reason・resume・管理履歴へ保存する。Handoff だけを正本にしない。
- 中断・引き継ぎ前と重要な失敗時は正本と Handoff を更新し、再開時は実状態と照合する。条件が変わっていない失敗を根拠なく繰り返さない。paused の解除後も残る待機・障害を再評価する。
- 同じ計画・同じ Session で回復できる場合は、失敗した Run を閉じ、停止確認または安全条件を確認して同じ Job に新 Run を記録できる。単発の Run 失敗だけで Job・Ticket を自動的に completed・canceled・blocked にしない。
- Session が無応答・再開不能なら、停止や残存副作用を確認し、旧 Run と未完了の旧 Ticket・Job を canceled で閉じる。Ticket の cancel_reason を記録し、同じ Task の新 Ticket を新 Session で開始する。refs で旧 Ticket の成果・結果・中止理由を参照する。
- Ticket の worker_id・session_id を途中で付け替えない。停止未確認の実行を引き継がず、危険な副作用が残る間は後続の危険な実行を開始しない。Ticket 中止と環境復旧を分けて確認する。
- 課題修復、別 Worker への依頼、範囲外の修正は通常の新 Ticket とし、refs で元 Ticket を参照する。元 Ticket が継続可能なら正本の解除条件と実際の課題解消を確認して再開する。別 Ticket の完了だけでブロック解除しない。

受け手へ渡す文脈は [作業文脈](context.md)、状態更新と中止は [状態と終了](state.md) を読む。
