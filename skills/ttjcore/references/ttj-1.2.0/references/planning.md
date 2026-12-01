# 計画と起票

Task・Ticket・Job の作成、範囲や依存を決めるときに読む。

- 起票前に、ユーザーの指示原本と予定する実装項目を照合する。目的・対象範囲・除外事項・完了条件を確認し、各TicketとJobがどの指示を満たすか確かめる。依頼にない作業や範囲からの逸脱は起票せず、結果を変える不明点があれば先に確認する。
- Project は長寿命の管理領域であり、リポジトリに限定しない。Project と Worker は意味の分かる name を持つ。
- Task・Ticket・Job は空でない `title` を持つ。Task・Job の目的と終える条件は、確認対象と合格状態が分かる `criteria` を1件以上書いて示す。同じ証拠から判定者によらず合否を出せるように書く。期限の指定がある場合だけ Task に deadline を記録する。
- Ticket は単一 Task に所属し、単一 Worker を担当に固定する。Job ごとの個別担当や Ticket 独自の criteria は設けない。
- Ticket の作業範囲を配下の Job で計画する。Ticket にだけ対象外の exclusions を記録し、実行時にも守る。手順が必要な Job にだけ instructions を補う。
- Job を最小実行単位とし、単一 Ticket の中で定義順に進める。子 Job、種別別の Job、独立 Request、複雑なワークフローを追加しない。
- Ticket と1件以上の当初の Job を一括確定し、初期 status は todo とする。確定した担当、既存 Job の順序と定義、Ticket の対象外を固定する。未終了の Task と Ticket では、Ticket の範囲内の Job を1件以上まとめて末尾に追加できる。追加操作は Ticket ごとに1回とし、同じ操作で appended を true にする。
- 先に completed になる必要がある Ticket だけを depends に指定する。情報共有の refs は開始条件に使わない。depends と保持中の未解決 Run.wait を合わせて循環を拒否し、解決済み wait は履歴に残して依存辺から外す。
- 範囲外の作業や別 Worker の独立作業は同じ Task の別 Ticket として扱う。会話の切断やセッション引き継ぎだけで既存の Ticket・Job を再作成しない。終端 Task に追加せず、未達の必須範囲を無記録で除外しない。Task の範囲変更は権限を持つ主体と変更前後・理由を記録する。
- 反復する工程は確定前のテンプレートや標準 Job 列を使い、後続 Ticket は前の成果・結果・中止理由を refs で参照する。系列を表示し、終了 Ticket を折りたたんで扱う。

JSON を作る場合は [JSON 形式](format.md) を読む。
