# 状態と終了

状態変更、`block` 分類、完了判定、中止を行うときに読む。

| `status` | 意味 |
| --- | --- |
| `todo` | 未着手 |
| `doing` | 着手済みで未終了。プロセスの稼働を必要としない |
| `waiting` | 現行計画内の外部結果・前提条件待ち |
| `paused` | 明示的な判断による保留 |
| `blocked` | 現行計画では続行できない計画外の問題 |
| `completed` | 完了判定を満たした終端 |
| `canceled` | 明示的に中止した終端 |

| `block` | 停止分類（`blocked` 時に `Ticket.block` / `Job.block` へ設定） |
| --- | --- |
| `ambiguity` | 仕様や要件の曖昧さにより判断・続行できない |
| `defect` | 実装不具合や再試行上限などにより続行できない |
| `dependency` | 先行 Ticket の中止・未達など依存前提により続行できない |
| `external` | 外部環境・外部権限・外部障害などにより続行できない |

- 担当 Worker（`Ticket.worker`）は Run の有無にかかわらず Ticket・Job の状態を更新できる。担当外 Worker、閉じた Run の名義、終端状態からの復帰を認めない。
- 開始前に担当 Worker、`depends` の全完了、先行 Job の全終端、現在 Job、停止確認または安全条件を確認する。同じ Ticket の別 Job を同時実行しない。親 Task が `paused`・終端なら開始しない。別 Ticket 起因の `waiting`・`blocked` だけでは独立した作業を止めない。
- 最初の実作業開始時は Job・Ticket・`todo` の親 Task を同時に `doing` にする。Task が `waiting`・`blocked` ならその状態と開始履歴を保持する。
- `paused` は明示解除し、残る待機・障害も解消してから再開する。`waiting`・`blocked` の解除は確認可能な証拠と正本の解除条件に従う。`paused`・`blocked` から直接 `completed` にしない。
- `Job` は `criteria` をすべて満たす証拠（`Project.artifacts[]` へ登録し `Job.evidence[]` で参照）を確認して `completed` とし、業務上の判定は `result` に分離する。`failed`・`changes_requested` などの判定結果と作業の終了は両立する。依頼送信や Run の終了だけでは完了にしない。
- `Ticket` は全 Job が `completed` または `canceled` になると `completed` に集約する。Ticket 自身が `canceled` ならそれを優先し、`Ticket.reason`（中止理由）を必須にする。次 Ticket の作成を待たず終了・アーカイブでき、終了時に揮発性の `Ticket.handoff` を消去する。
- `Task` は Ticket が1件以上あり全 Ticket が終端で、全 `criteria` と正式納品物（`Task.artifacts[]`）が成立したときに、最終確定の権限を持つ主体が完了を確定する。Ticket 件数や中止 Job を含む処理終了だけで達成を判断しない。Task 完了後も `Project` 配下の `Knowledge`・`Artifact`・`Finding` は残る。
- 中止は未終端の子孫へ反映し、有効 Run を閉じて停止を要求する。終端済みの子は保持する。遅延通知で状態を復活させず、後続実行の前に実際の停止や残存副作用を確認する。

Run 終了後の待機証拠や実行記録は [Run](runs.md)、再試行・障害解除は [復旧と引き継ぎ](recovery.md) を読む。
