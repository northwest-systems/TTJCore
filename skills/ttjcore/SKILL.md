---
name: ttjcore
description: TTJCoreでProject・Task・Ticket・Job・Run・Worker・Session・Knowledgeを管理し、CLIやJSON-RPCでCRUD、Runの記録、statusの変更、eventの監視を行う。対象 Task・Ticket の Knowledge と Handoff の参照を含め、TTJに従う作業をLLMから進める場合に使う。
---

# TTJCore

TTJ の作業規則は同梱の [TTJ 1.2.0 スキル](references/ttj-1.2.0/SKILL.md)から、依頼に対応する短い参照文書だけを読む。JSON の読み書きには [JSON 形式](references/ttj-1.2.0/references/format.md)を追加する。[ライセンス](references/ttj-1.2.0/LICENSE)も同梱する。規格全文・記入例・利用例はスキル外の `docs/ttj-1.2.0/` に配置する。

Core の操作では実機の `ttjcore methods` で対応 method・field を確認する。詳細が必要な場合は [protocol](references/protocol.md) の接続・record・状態・レビュー・event など、該当する節だけを確認する。

レビューは固定担当の 1 Ticket・1 Session で依頼、結果受領、同じ完了条件内の修正と検証まで扱う。差し戻し時の修正 Job は 1 回にまとめる。修正後の再レビューでは Task の Handoff を確認し、同じ Task の後続 Ticket を別 Session で開始する。操作順は[レビューの Core 利用契約](references/protocol.md#レビューの依頼受領引き継ぎ)を参照する。

## セッション開始・引き継ぎ時の作業文脈

Core へ直接接続する。標準接続では `ttjcore ensure` で準備し、別プロファイルでは全コマンドに同じ `--home <data-dir>` を指定する。

- **Ticket または Job が決まっている場合**：`ticket.snapshot` で対象レコード、親 Task、関係する Handoff と Knowledge をまとめて読む。Knowledge 本体は `Project.knowledges[]` に保管し、対象 Ticket の `knowledges[]` が参照する `active` の版だけを返す。親 Task の参照は継承しない。
  ```sh
  ttjcore call ticket.snapshot --params '{"id":"<ticket-id>"}'
  ```
- **Task だけが決まっている場合**：配下の対象 Ticket を特定する。Task の `knowledges[]` を管理・履歴調査で確認する場合だけ、`knowledge.list` に Task ID を指定する。
  ```sh
  ttjcore call knowledge.list --params '{"task":"<task-id>"}'
  ```
- **対象がまだ決まっていない場合**：依頼内容や選択中の作業から Task・Ticket を特定する。所属 Project が分かっていれば `task.list` を親 Project で絞って候補を確認する。
- Ticket から参照されない Knowledge や置換済みの版は、`knowledge.get` や Project 単位の一覧で調査する。作業へ採用する際は `ticket.update` の `patch.knowledges` に Knowledge ID の配列を指定する。空配列で解除する。
- Knowledge の理由・根拠は `content` 本文に記載する。誤字の訂正は現行版の `knowledge.update`、世代更新は原則 `knowledge.create` の `supersedes` で行う。置換済みの版は更新できない。新版の採用は Ticket の参照を明示的に更新する。
- 作業継続や担当交代の申し送りは `target_ticket_id` で受け手を指定する。再レビューでは `rereview_of` が示す修正元の申し送りを確認する。再開条件・前提依存・中止理由・成果物は永続レコードを確認する。

## 更新・実行・運用ルール

変更には実際のactor、reason、再送用の固有operationを指定する。稼働中の Run による変更では現行 run を指定する。担当 Session は Run の有無にかかわらず、Ticket・Job の状態変更に `status.set` の `mode: "session"` を指定できる。管理・範囲変更・文書importではmode=managementと外部設定で許可された管理主体を指定する。記録した Run の終了後に届いた証拠を取り込む際は job.accept_evidence で wait の解決と Job の遷移をまとめて確定する。IDは通常省略してCoreの発行結果を使う。更新・削除・statusの変更では最新のrevisionを使う。同じ操作の再送はoperationとrequestを維持し、conflict時は読み直す。

Ticketはtask_idで1つのTaskに所属し、確定後のworker_id・session_idは変更しない。実行時のactorには固定のworker_id・session_idをこの順で指定する。Taskの作成ではProject IDをparams.parentに渡し、空でないtitleと、証拠から一意に合否を判定できるcriteriaを指定する。Ticketと全Jobを一括作成し、固定されたobjective・criteria・instructions・Jobの順序を後から書き換えない。summaryやiconはrecordとは別のdisplayに指定する。

実行前にdependsと先行Jobを確認する。実行試行を任意で記録する場合は run.start・run.finish を使う。Coreはコマンドかどうかを判別しない。最小作業単位はJobとし、進捗率・進捗メッセージ・現在作業を別途記入しない。Job を completed にする前に criteria を確認する。statusやTask.handoffs、resumeは実態に合わせて記録する。Coreはagentのprocessを起動・停止・自動検出しない。

Taskの完了と削除を分ける。task.purgeはTask自身と配下がcompletedまたはcanceledで有効なRunがなく、他TaskのTicketから参照されていない場合だけ使う。対象Taskと全配下を物理削除し、詳しい履歴と再送データを要約・失効記録へ整理する。必要な詳しい内容は日々ProjectのKnowledgeへ保存し、Task削除に連動してKnowledgeを失わせない。理由の入力は不要で、actor・id・revisionと再送用operationを指定する。storageがpendingなら、削除は完了したが容量回収は未完了であることを伝える。

監視はCoreのevents.wait、またはrpcのevents.subscribeを使う。最後に受け取ったcursorから再接続する。UIから状態を取得しない。
