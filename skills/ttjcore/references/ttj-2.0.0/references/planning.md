# 計画と起票

Task・Ticket・Job の作成、範囲や依存を決めるときに読む。

- 起票前に、ユーザーの指示原本と予定する実装項目を照合する。目的・対象範囲・除外事項・完了条件を確認し、各 Ticket と Job がどの指示を満たすか確かめる。依頼にない作業や範囲からの逸脱は起票せず、結果を変える不明点があれば先に確認する。
- `Project` は長寿命の管理領域であり、リポジトリに限定しない。`Project` と `Worker` は意味の分かる `name` を持つ。
- `Task`・`Ticket`・`Job` は空でない `title` を持つ。`Task`・`Job` の目的と終える条件は、確認対象と合格状態が分かる `criteria` を1件以上書いて示す。同じ証拠から判定者によらず合否を出せるように書く。期限の指定がある場合だけ `Task` に `deadline` を記録する。
- `Ticket` は単一 `Task`（`task`）に所属し、単一 `Worker`（`worker`）を担当に固定する。Job ごとの個別担当や Ticket 独自の `criteria` は設けない。
- `Ticket` の作業範囲を配下の `Job` で計画する。対象パスは `Ticket.paths`・`Job.paths` に、やらないこと（対象外）は `Ticket.exclusions` にのみ記録し、実行時にも守る。必要に応じて `Ticket.permissions`（許可事項）・`Ticket.noask`（通常確認の省略事項）を明記し、手順が必要な `Job` には `instructions` を補う。
- `Job` を最小実行単位とし、単一 `Ticket` の中で定義順に進める。子 Job、種別別の Job、独立 Request、複雑なワークフローを追加しない。
- `Ticket` と当初の `Job` を一括確定し、初期 `status` は `todo` とする。確定後の担当、Job の順序、`title`・`criteria`・`instructions`・`exclusions` を無断で変更しない。追加の Job 挿入が実行された場合は `Ticket.appended` で記録する。
- 先に `completed` になる必要がある Ticket だけを `depends` に指定する。情報共有の `refs`（`{ ticket, kind?, note? }`）は開始条件に使わない。`depends` と保持中の未解決 `Run.wait` を合わせて循環を拒否し、解決済み `wait` は履歴に残して依存辺から外す。
- 範囲外の作業や別 Worker の独立作業は同じ Task の別 Ticket として扱う。また作業中に見つかった範囲外の課題や改善提案は、無関係な Ticket に混ぜず `Project.findings[]`（`fnd-*`）へ記録する。
- 会話の切断やセッション引き継ぎだけで既存の Ticket・Job を再作成しない。終端 Task に追加せず、未達の必須範囲を無記録で除外しない。Task の範囲変更は権限を持つ主体と変更前後・理由を記録する。
- 反復する工程は確定前のテンプレートや標準 Job 列を使い、後続 Ticket は前の結果・中止理由を `refs` で、成果物を `Project.artifacts[]`（`art-*`）で参照する。系列を表示し、終了 Ticket を折りたたんで扱う。

JSON を作る場合は [JSON 形式](format.md) を読む。
