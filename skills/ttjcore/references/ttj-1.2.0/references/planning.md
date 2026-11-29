# 計画と起票

Task・Ticket・Job の作成、範囲や依存を決めるときに読む。

- Project は長寿命の管理領域であり、リポジトリに限定しない。Project と Worker は意味の分かる name を持つ。Session は単一 Worker に属する。
- Task は必須の `title` と1件以上の `criteria` を持つ。criteria は確認対象と合格状態を示し、同じ証拠から判定者によらず合否を出せるように書く。期限の指定がある場合だけ Task に deadline を記録する。
- Ticket は単一 Task に所属し、単一 Worker・単一 Session を担当に固定する。Job ごとの個別担当や Ticket 独自の criteria は設けない。
- Ticket・Job の objective に達成したいことを書く。Ticket にだけ対象外の exclusions を記録し、実行時にも守る。手順が不足する Job にだけ instructions を補う。
- Job を最小実行単位とし、単一 Ticket の中で定義順に進める。子 Job、種別別の Job、独立 Request、複雑なワークフローを追加しない。
- Ticket と当初の Job を一括確定し、初期 status は todo とする。確定後の担当、Job の順序、objective・criteria・instructions・対象外を変更しない。レビュー差し戻しの受領時だけ、範囲内の修正 Job を1回まとめて末尾へ追加できる。
- 先に completed になる必要がある Ticket だけを depends に指定する。情報共有の refs は開始条件に使わない。depends と保持中の未解決 Run.wait を合わせて循環を拒否し、解決済み wait は履歴に残して依存辺から外す。
- 修正・再実行・再レビュー・担当交代は同じ Task の後続 Ticket として扱う。終端 Task に追加せず、未達の必須範囲を無記録で除外しない。Task の範囲変更は権限を持つ主体と変更前後・理由を記録する。
- 反復する工程は確定前のテンプレートや標準 Job 列を使い、後続 Ticket は前の成果・結果・中止理由を refs で参照する。系列を表示し、終了 Ticket を折りたたんで扱う。

JSON を作る場合は [JSON 形式](format.md)、レビューの境界は [レビュー](review.md) を読む。
