# 任意の Run 記録

実行試行やその待機・終了を記録するときに読む。

- `Run`（`run-*`）は Job 内の `runs[]` に保持する任意の実行試行記録。コマンド実行かどうかにかかわらず同じ形式で記録する。Run がなくても担当 Worker は状態を更新できる。Job 内の通算回数に一律の上限を設けない。
- 新 Run は担当 Worker（`Ticket.worker`）が現在 Job に対して開始する。前提 Ticket（`depends`）の全完了、先行 Job の全終端、対象 Ticket・Job が `todo` または `doing`、親 Task が `paused`・終端でないことを確認する。同一 Ticket の有効 Run は最大1件。
- `started` は実作業開始時刻。実行中は `result`・`ended` を持たず、終了確定時に `result` と確認できる `ended` を記録して Run を閉じる。Run の終了だけでは Job を完了にしない。
- 閉じた Run や担当外 Worker からの直接更新を拒否する。実行更新に Run を使う場合は現在の有効 Run を照合する。実際の停止は実行側が確認し、停止要求の記録だけで停止済みとみなさない。
- 計画内の待機は `Run.wait` の単一オブジェクトに `target`・`condition`・`since`・`timeout`・`resolved`・`watch`（外部監視連携）を保持する。再開位置は `Run.wait` ではなく `Job.resume` に記録し、Job 直下に詳細な待機構造を追加しない。`paused`・`blocked` 中も未解決待機を保持する。
- 終了後に到着した外部証拠は、担当 Worker または認可された主体が現在 Job の `criteria` と待機条件に照合する。Ticket が `paused`・`blocked`・終端、親 Task が `paused`・終端なら進めない。閉じた旧 Run の実行権を復活させない。
- 待機の解決（`Run.wait.resolved`）、Job の待機解除や完了、Ticket の集約、監査履歴を原子的に確定する。別 Ticket の完了待ちは、その Ticket の確認済み `completed` を必要とする。

状態の意味と完了判定は [状態と終了](state.md)、再試行や担当外 Worker への移行は [復旧と引き継ぎ](recovery.md) を読む。
