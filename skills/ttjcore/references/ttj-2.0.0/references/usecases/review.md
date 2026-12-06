# レビューの運用例

レビューは TTJ 固有の仕組みではない。レビューを依頼・受領するときだけ読む。

- 依頼と結果受領を通常の `Job` として計画する。`criteria` には確認対象と結果受領・保存の条件を書く。
- 判定は `Job.result`（例：`approved` / `changes_requested`）、レビュー記録などの根拠は `Project.artifacts[]`（`art-*`, `kind: "report"` 等）に登録して `Job.evidence[]` で参照する。差し戻し判定でも、受領と記録の `criteria` を満たせば Job は `completed` にできる。
- 元の計画に含まれる修正・検証は未完了 Job で続ける。範囲外の作業や別 Worker の独立作業が必要な場合だけ、同じ Task の別 Ticket を使い、`refs`（`{ ticket, kind?, note? }`）で元の結果を参照する。
- レビュー中に見つかった別件の不具合や改善提案は、`Project.findings[]`（`fnd-*`, `kind: "issue" | "proposal"`）に記録する。
- 次の確認点は受け取る側の `Ticket.handoff`（`{ content, updated }`）と `Job.resume` に残す。PR や指摘への対応表のために専用フィールドを追加せず、PR やレビュー記録も `Artifact` として扱う。
- 専用 API、レビュー回数の上限、修正 Job 追加の例外、別セッションでの再レビューを TTJ から強制しない。再確認も既存の状態更新・成果物参照で扱う。

共通の完了判定は [状態と終了](../state.md)、文脈の受け渡しは [作業文脈](../context.md)、Artifact・Finding の記録は [長期資産（Knowledge・Artifact・Finding）](../knowledge.md) を読む。
