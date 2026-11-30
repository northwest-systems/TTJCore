# JSON 形式

JSON の作成・編集・検証を行う場合に読む。

ルートは protocol、workers、project、tickets の4キー。protocol は TTJ/1.2.0。project は単一オブジェクト、その他の集合は配列とする。空配列と未記載の project は省略でき、読み込み時の省略配列は空として扱う。子レコードへ版情報を転記しない。

| 配置 | 内容 |
| --- | --- |
| workers[] | Worker 本体 |
| project.knowledges[] | Knowledge 本体 |
| project.tasks[] | Task 本体 |
| tickets[] | task_id で Task を参照する Ticket 本体 |
| tickets[].jobs[] | 実行順の Job 本体 |
| tickets[].jobs[].runs[] | 任意の実行試行 |
| Task.knowledges[] / Ticket.knowledges[] | Knowledge ID の参照 |

Task に tickets・jobs・project をネストしない。Job・Run に親 ID や順序番号を重複記入せず、Ticket.jobs を ID 配列と別実体へ分離しない。Task 側と Ticket 側の分割ファイルでも同じルート形式を使う。

| レコード | 必須項目 | 任意・条件付き項目 |
| --- | --- | --- |
| Worker | id, name | — |
| Project | id, name | knowledges, tasks |
| Task | id, title, criteria | status, deadline, resume, handoffs, knowledges |
| Ticket | id, task_id, worker_id, title。作成時は jobs を1件以上 | appended, exclusions, status, depends, refs, knowledges, artifacts, resume。canceled の場合は cancel_reason |
| Job | id, title, criteria | instructions, status, result, artifacts, resume, run, runs |
| Run | id, started | ended, result, wait |
| Knowledge | id, content | status, supersedes |

- Task・Ticket・Job の title は空でない文字列。Task・Job の criteria は空でない文字列配列。Knowledge に basis・applies_to を持たせない。
- status の初期値は todo。Knowledge の初期状態は active。Task・Ticket の knowledges は同じ Project の Knowledge ID 配列。
- depends は Ticket ID 配列。refs の各要素は ticket_id と任意の kind・note を持つ。artifacts・exclusions は文字列配列。
- Handoff は current_ticket_id、current_job_id、worker_id、target_ticket_id、received_by_ticket_id、context、stop_position、blockers、notes、updated を状況に応じて保持する。blockers・notes は文字列配列。旧単数 handoff は1件として読める。
- Ticket・Job の作業文脈 `context` は読み出し時の文字列配列。保存レコードの `Handoff.context` は文字列。
- Run.wait は配列にせず単一オブジェクト。target、condition、since、resume_point、timeout、resolved を保持する。deadline・日時にはタイムゾーンを付ける。
- Project・Task・Ticket・Job・Run の ID は接頭辞 pj・tsk・tkt・job・run と、英数字6桁または8桁の系列、1始まりの正の連番をハイフンでつなぐ。
- 新規 Worker ID は wkr- の後に固有の英数字9桁。既存 Worker ID と参照は保持する。Session 情報は TTJ JSON に保存しない。

Knowledge の状態と更新は [Knowledge](knowledge.md)、Run の制約は [Run](runs.md) を読む。
