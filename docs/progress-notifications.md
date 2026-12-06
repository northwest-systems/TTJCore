# Job の監視と端末通知

作業の最小単位は Job です。進捗率・進捗メッセージ・現在作業を別途記入せず、Job の順序・状態・`title` から表示を生成します。`run.progress` は廃止しました。Run の記録は任意で、Core は実行がコマンドかどうかを判別しません。

`TTJ/2.0.0` / `ticket.snapshot` は、対象 Ticket、親 Task、現在 Job、Job の最新 Run、作業文脈 `context`、監視用 `cursor` を同じ読み取りトランザクションから返します。`context` は、Ticket が参照する active な Knowledge の本文と、その Ticket に関係する Handoff の内容をまとめた文字列配列です。

```sh
ttjcore --profile work watch <ticket-id>
ttjcore --profile work watch <ticket-id> --osc7501
```

既定は snapshot の JSON を1行ずつ出力します。OSC 出力は端末接続時だけ使用できます。監視は読み取り専用で、Ticket が completed/canceled になると最終表示後に終了します。Ctrl+C は監視だけを停止します。監視の変更通知には events.wait を使います。

OSC 7501 の app は ttjcore、title は現在 Job（なければ Ticket）の `title`、msg は状態と題名 です。completed は done、doing・waiting は Run の有無にかかわらず working、todo・canceled・paused・blocked・停止要求中は idle、接続失敗は error を出します。blocked は msg に明記し、ユーザーへの質問とは推測しません。進捗率は出力しません。

title/msg は UTF-8 の標準 Base64 に変換し、制御文字を空白へ置換して文字境界を保ったまま192/2048 bytes以内に収めます。符号化には既存の base64 crate を使います。Task の達成率を Ticket 件数から生成せず、成果の合否は criteria と証拠で判定します。

For a compact view, use `ttjcore --profile work work brief <ticket-id> --json`. The selected Job and the receiving Ticket expose `record.block` while blocked. Use `work watch list --active` for external watch declarations and unresolved Run watches.
