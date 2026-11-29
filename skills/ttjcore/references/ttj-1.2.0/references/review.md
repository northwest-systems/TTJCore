# レビューと差し戻し

レビュー依頼、結果受領、修正、再レビューで読む。

- 1 Ticket・1 Session で1回のレビュー依頼、結果受領、同じ完了条件内の修正と検証まで扱う。レビュー・調査・承認も通常の Ticket・Job で表す。
- レビュー依頼時は review.job_id で担当 Job を示す。受領した業務判定は review.outcome に approved または changes_requested を記録する。レビュー Job の completed と判定結果を分離する。
- 初回承認なら Ticket の処理を終える。差し戻し受領時は範囲内の修正 Job を末尾へ1回一括追加できる。同じ受領の再送を重複させず、別の2回目は拒否する。範囲外の指摘は採用する場合に別 Ticket とする。
- 修正と検証後は Task.handoffs[] の該当要素へ PR、修正後コミット、各指摘への対応と検証結果、次に確認する点を残す。他の申し送りは保持する。
- 再レビューは同じ Task の別 Session の後続 Ticket で行い、rereview_of に修正元 Ticket を指定する。その Ticket の最初の作業操作として依頼し、対応する Handoff だけを received_by_ticket_id で受領する。
- 修正・再レビューのために完了済み Job を巻き戻したり、新しい Task を増殖させたりしない。Ticket の処理終了と Task の成果達成は別に判定する。

review 用 Handoff の review オブジェクトは pr、commit、findings、next_check を持つ。各 finding は finding、response、verification を持つ。

通常の申し送りは [作業文脈](context.md)、新規 Ticket の計画は [計画](planning.md) を読む。
