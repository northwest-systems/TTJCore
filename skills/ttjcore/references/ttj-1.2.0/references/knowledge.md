# Knowledge の記録と採用

長期知識の作成、訂正、世代更新、Ticket への採用で読む。

- Knowledge 本体は Project.knowledges[] に保管する。Ticket.knowledges[] は同じ Project の Knowledge ID を参照する。Knowledge 自身は適用先参照を持たない。
- 指定 Ticket が参照する active な版の本文を作業文脈 `context` に含める。Task.knowledges[] は保管・管理用であり、配下 Ticket へ自動配布しない。
- content 本文に内容と根拠・判断理由・出典をまとめる。basis は使わない。元 Task・Ticket がなくても経緯を理解できるようにし、未確認の内容や予定を確認済みの事実として扱わない。
- 状態は active と supersed の2値。新規は active とする。現在採用している予定も active とし、振り返り・再発障害・判断理由の調査では supersed も参照できる。
- 誤字など意味を変えない訂正は現行の active 版を update する。内容の世代更新は原則として新規記録の supersedes で同じ Project の active な旧版を参照する。旧版の supersed と新版の active を同時確定する。
- 置換済み版の本文・状態・表示を更新しない。再採用する場合も新しい版を作る。自己参照・循環・履歴を失う上書きを禁止し、変更主体・時刻・理由・変更前後を履歴に残す。
- 新版を採用する Ticket の knowledges[] を明示的に更新する。使わなくなった知識は理由を残して supersed にできる。
- Handoff からは再利用する知見だけを選別し、全文を無条件に複製しない。Task の終了・削除に連動して Project の知識を失わせない。

セッション開始時の読み込みと申し送りは [作業文脈](context.md) を読む。
