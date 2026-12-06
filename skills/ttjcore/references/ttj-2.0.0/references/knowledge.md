# 長期資産（Knowledge・Artifact・Finding）

長期知識（`Knowledge`）・成果物台帳（`Artifact`）・別件メモ（`Finding`）の作成、訂正、世代更新、採用で読む。3種類はいずれも `Project` 配下に永続保管し、`Task` が完了・削除されても失わせない。

## Knowledge（`project.knowledges[]` / `knw-*`）

- 本体（`id`, `content`, `status`, `prev`）は `project.knowledges[]` に保管し、`Ticket.knowledges[]` から同じ Project の Knowledge ID を参照する。`Task.knowledges[]` は保管・管理用であり、配下 Ticket の作業文脈へ自動配布しない。
- `content` 本文に確定した内容と根拠・判断理由・出典をまとめる。元 Task・Ticket がなくても経緯を理解できるようにし、迷いや未確認事項を確定事項として書かない。
- `status` は `active` と `replaced` の2値。新規作成時は `active` とし、作業文脈には `active` な版だけを含める。
- 誤字など意味を変えない訂正は現行の `active` 版を更新する。内容の世代更新は新規記録の `prev` で同じ Project の `active` な旧版を参照し、旧版の `replaced` と新版の `active` を同時確定する。
- `replaced` 済みの版の本文・状態は更新しない。再採用する場合も新しい版を作る。新版を採用する Ticket の `knowledges[]` を明示的に更新する。
- `Ticket.handoff` からは再利用する知見だけを選別して昇格させ、一時メモを無条件に複製しない。

## Artifact（`project.artifacts[]` / `art-*`）

- 作成したファイル・URL・PR・コミット・レポート・画像の実体情報（`id`, `title`, `kind`, `uri`, `summary`, `task`, `job`, `prev`, `status`）は `project.artifacts[]` に一元保管する。`kind` は `file` / `url` / `pr` / `commit` / `report` / `image` の6値。
- `Task.artifacts[]` は正式納品物として `art-*` ID を参照し、`Job.evidence[]` は完了確認の証拠として `art-*` ID を参照する。Ticket や Job に生のファイルパス列を重複保持しない。
- 同一成果物を改訂して新しい版を作った場合は、新版を `status: "active"`、旧版を `status: "replaced"` とし、新版の `prev` で直前の旧版 `art-*` を指す。

## Finding（`project.findings[]` / `fnd-*`）

- 作業中やレビュー中に見つけた「別件の不具合（`kind: "issue"`）」や「改善提案（`kind: "proposal"`）」は、今の Ticket に関係なくても捨てずに `project.findings[]` に記録する。
- `summary`（必須）に加え、`detail`・`paths`・`fingerprint`（重複照合キー）・`status`（`open` / `triaged` / `accepted` / `deferred` / `dismissed` / `resolved`）・`tickets`（先頭が初回報告 Ticket、末尾が最新 Ticket）・`count`（報告回数）・`reason`（却下・保留理由）を保持する。
- 同じ `fingerprint` に該当する別件が再発見された場合は重複起票せず、既存 `Finding` の `tickets` 末尾への追記と `count` の加算で集約する。
- トリアージで確定した恒久知見は `Knowledge` への昇格を、対応が必要な項目は新規 `Task`・`Ticket` の起票を検討する。

セッション開始時の読み込みと申し送りは [作業文脈](context.md) を読む。
