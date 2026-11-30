# TTJCore protocol

TTJCore 0.2.0 の CLI・JSON-RPC の仕様です。現在の `protocol` は `TTJ/1.2.0` です。`TTJ/1.1.0` のリクエストも受け付け、応答と購読通知には受け付けた版を使います。UI や LLM などのクライアントは、この文書と `ttjcore methods` でインターフェースを確認できます。

TTJ の通常作業は同梱の [TTJ 1.2.0 スキル](ttj-1.2.0/SKILL.md)から、必要な用途別文書だけを参照します。規格全文と詳しい記入例はスキル外の [規格本文](../../../docs/ttj-1.2.0/specification.md)・[JSON 参照形式](../../../docs/ttj-1.2.0/json-format.md)に分離しています。

## 接続とCLI

CoreはDBへの接続を所有します。clientとの通信はWindowsではnamed pipe、Linux・macOSではUnix domain socketです。TCPポートは開きません。

```sh
ttjcore ensure
ttjcore methods
ttjcore call project.list
ttjcore call METHOD --params JSON
ttjcore call METHOD --file /path/to/params.json
ttjcore rpc
ttjcore stop
```

- `ensure`はDBを初期化し、Coreを常駐起動する。すでに起動中なら再利用する。
- `call`は1つのmethodを呼び、JSON-RPC responseをstdoutへ返す。paramsを省略すると`{}`。
- `rpc`はstdio bridge。stdin・stdoutを開いたまま複数のrequestやeventを扱える。
- `methods`はCoreを起動せずmethod・fieldの情報を返す。同じ情報を`rpc.discover`でも取得できる。
- `stop`は同じprofileのCoreを停止する。TTJのrecordは変更しない。
- `watch TICKET [--osc7501]`は対象Ticketの現在のJobと状態を監視する。既定は1行ずつJSON、OSC形式は端末出力のみ。

profileは`--home <data-dir>`、未指定時は`TTJCORE_HOME`で選びます。両方を省略するとWindowsは`LOCALAPPDATA/.ttjcore`、Linux・macOSは`$HOME/.ttjcore`です。すべてのclientで同じprofileを使ってください。

```sh
ttjcore --home /path/to/profile ensure
ttjcore --home /path/to/profile call project.list
ttjcore --home /path/to/profile rpc
```

標準DBはprofile内の`core.sqlite`です。`TTJCORE_DATABASE_URL`はensure・init・serveが使用し、call・rpcは使用しません。起動済みのCoreはDB設定を変更しても切り替わりません。

## JSON-RPC

UTF-8の1行にJSON-RPC 2.0 requestまたはbatchを入れ、改行で区切ります。responseとeventも1行ずつ返ります。stdoutに診断messageは混在させません。

```json
{"jsonrpc":"2.0","protocol":"TTJ/1.2.0","id":"query-1","method":"project.snapshot","params":{"id":"<project-id>"}}
```

`id`はstring・number・nullを使用できます。通常のrequestで`id`を省略するとnotificationとして処理し、responseを返しません。batchではnotificationを除いたresponseの配列を返します。`events.subscribe`と`core.stop`は`id`付きの単独requestを使ってください。

call・rpcはprofileの接続情報からtokenを読み、IPC requestの`auth`へ自動で付与します。直接IPCへ接続するclientにも`auth`が必要です。接続情報を保存する`connection.json`やtokenを共有・記録しないでください。

responseにはrequestと同じ`protocol`・`id`、および`result`または`error`が入ります。

```json
{"jsonrpc":"2.0","protocol":"TTJ/1.2.0","id":"query-1","error":{"code":-32004,"message":"Record not found"}}
```

## Recordとmethod

Project → Task → Ticket → Job の階層を持ち、Run は Job、Knowledge は Project に属します。Ticket は worker_id で担当 Worker を指定します。Session・会話は TTJWeb など利用環境の情報とし、TTJCore に Session レコードや session_id は保存しません。会話・接続が変わっても既存 Ticket・Job を作り直しません。

作成時の id を省略すると、Worker は wkr- の後に固有の英数字9桁を付けて発行します。Project・Task・Ticket・Job・Run は各接頭辞と系列・連番で採番します。Knowledge は別形式です。削除済み ID は再利用しません。

| record | required field | optional field |
|---|---|---|
| Worker | name | id |
| Project | name | id |
| Task | title, criteria。params.parentにProject ID | id, deadline, resume, handoffs, knowledges |
| Ticket | task_id, worker_id, title, jobs（1件以上） | id, exclusions, depends, refs, knowledges, artifacts, resume |
| Job | title, criteria | id, instructions, run |
| Knowledge | content。params.parentにProject ID | id, supersedes |

当初の Job は `ticket.create` の `record.jobs` に実行順で1件以上指定します。Run を使う Job は作成時に `run: true` を指定します。各 Job の `runs` には実際に開始した Run を格納します。状態更新は Run の有無にかかわらず利用できます。

`job.create` は未終了 Ticket の末尾へ1件以上の Job を1回の操作で追加します。`parent` に Ticket ID、`revision` に Ticket の revision、`jobs` に Job 定義を実行順で指定します。表示設定は各 Job の `display` に指定できます。成功時は追加した Job の wrapper 配列を同じ順序で返し、Ticket の `appended` を `true` にします。

| field | 型・扱い |
|---|---|
| actor | 空でないstring配列。実際のparticipantを指定 |
| reason | 履歴用文字列。Task・Job の中止、Ticket の依存変更、後継なしの Knowledge の廃止で Core が入力を必須とする |
| criteria | 空でないstring配列 |
| exclusions | Ticketの除外事項を示すstring配列 |
| depends | Ticket ID配列。循環は不可 |
| handoffs | Task の揮発性の申し送り配列。完了時に除去。旧 handoff は1件として読み取る |
| resume | string |
| deadline | timezone付きRFC 3339 string |
| worker_id | Ticketの固定担当を示すID |
| revision | 最新の参照結果にあるinteger |

| method | params・response |
|---|---|
| `<kind>.get` | `id`。record wrapperを返す |
| `<kind>.list` | optionalの`parent`・`project`で絞り込み。`items`と`cursor`を返す |
| `<kind>.create` | `actor, record`。Job・Runを除く |
| `<kind>.update` | `actor, id, revision, patch`。Runを除く |
| `<kind>.delete` | `actor, id, revision`。Job・Runを除く |
| `project.snapshot` | Projectの`id`。`project, tasks, timeline, knowledge, dependencies, cursor`を返す |
| `ticket.snapshot` | Ticket または Job の `id`。`project_id, task, ticket, job, run, context, cursor` を原子的に返す |
| `timeline.list` | `project`。履歴の配列を返す |
| `status.set` | `actor, id, revision, status` |
| `task.purge` | `actor, id, revision`。終了したTaskと全配下を物理削除し要約履歴を保持 |
| `run.start` | `actor, job, revision`。revisionはJobの値 |
| `run.finish` | `actor, id, revision, result`。id・revisionはRunの値 |
| `core.stop` | IPC・rpc経由でCoreを停止。recordの変更とは別の操作 |

`<kind>`は`project`・`task`・`ticket`・`job`・`run`・`knowledge`・`worker`です。削除済みをget・list・timeline.listで読む場合は`include_deleted:true`を指定します。

record wrapperには`kind, record, revision, deleted, started, active, constraints, display`が入ります。`kind`は対象の種類、`record`がTTJの内容です。変更responseの`result.operation`がoperation ID、`result.value`が変更結果です。`run.start`のvalueは`run`・`job`のwrapperを含みます。

`timeline.list`とsnapshotの`timeline`には、各履歴の対象種別を`kind`で返します。値は`project`・`task`・`ticket`・`job`・`run`・`knowledge`・`worker`です。物理削除後の要約履歴にも種別を保持します。

`project.snapshot`の`tasks`は`{task, tickets}`、各Ticketは`{ticket, jobs}`です。これらのrecordはwrapperで返り、`jobs`は実行順です。snapshotの`knowledge`は`active`なKnowledgeを返します。

`knowledge.list` に `task` または `ticket` を指定すると、作業対象に適用する `active` の Knowledge を `items` で返します。`task` は Task の `knowledges[]` が参照する項目を管理・調査用に返します。`ticket` は Ticket の `knowledges[]` が参照する項目だけが対象で、親 Task の参照は含めません。管理や履歴調査では `parent` または `project` で一覧を取得し、ID が分かる場合は `knowledge.get` を使います。

`ticket.snapshot` は Ticket ID または Job ID を `id` に指定します。対象 Ticket、親 Task、Job、Job の最新 Run、作業文脈、監視用 `cursor` を単一の読み取りトランザクションで返します。Ticket ID で取得すると現在 Job、Job ID で取得すると指定した Job が返ります。

作業文脈は `result.context` の文字列配列です。対象 Ticket の `knowledges[]` が参照する `active` の Knowledge の `content` と、対象に結びつくか対象 Ticket 宛ての Handoff を含みます。Job ID を指定した場合、申し送りは Ticket 共通分、指定 Job の分、Ticket 宛ての分が対象です。各 Handoff の `context`、`stop_position`、`blockers`、`notes` は一つの文字列にまとめます。空白だけの項目を除き、該当がなければ `[]` を返します。

`ticket.snapshot` の従来の `result.knowledge` と `result.task.record.handoff`・`handoffs` は `result.context` に置き換わります。管理用のレコードは `knowledge.get`・`knowledge.list` や `task.get` で確認できます。

Knowledge 本体は `Project.knowledges[]` に保管します。Ticket は `knowledges[]` に同じ Project の Knowledge ID を保持し、`ticket.create` または `ticket.update` の `patch.knowledges` で参照を指定します。空配列で解除できます。Knowledge 自身は適用先参照を持ちません。Task の `knowledges[]` は保管・管理用で、配下 Ticket へ継承しません。

Ticket 作成時は存在する Worker の worker_id を必須指定します。作成時の担当 Worker と既存 Job の順序を保持します。

### 作業の申し送り

中断からの再開や担当交代、後続作業への申し送りは `task.update` の `patch.handoffs` に保存できます。同じ Task の別 Ticket 宛てにするには `target_ticket_id` を指定します。受け手は自身の Ticket ID または Job ID で `ticket.snapshot` を呼び出します。受領を記録する場合は該当の申し送りに同じ Ticket ID を `received_by_ticket_id` として保存できます。

## CRUDと再送

次の内容を`project.json`へ保存し、`ttjcore call project.create --file project.json`で作成できます。

```json
{"actor":["operator"],"reason":"Projectを作成する","operation":"example-project-create","record":{"name":"Example"}}
```

作成IDは`result.value.record.id`に返ります。以降の`<project-id>`・`<task-id>`などは、実際に返されたIDへ置き換えてください。

Ticketの作成paramsの例:

```json
{"actor":["operator"],"reason":"作業計画を登録する","operation":"example-ticket-create","record":{"task_id":"<task-id>","worker_id":"<worker-id>","title":"案内を完成させる","jobs":[{"title":"案内を書く","criteria":["必要事項がある"]},{"title":"GitHubでreviewする","criteria":["review結果がある"],"display":{"icon":"github"}}]}}
```

変更には actor が必要です。reason を指定すると履歴に残ります。担当 Worker の actor は [worker_id] です。Ticket・Job は Run なしでも更新でき、run を渡す場合は現在の有効 Run を検証します。担当外 Worker や閉じた Run の更新を拒否します。

管理経路では `mode:"management"` を明示し、操作ごとに許可された主体を `actor` に1件指定します。許可主体は Core 起動時の `TTJCORE_MANAGEMENT_ACTORS`（JSON 文字列配列）で設定し、既定では管理権限を付与しません。例えば PowerShell では `$env:TTJCORE_MANAGEMENT_ACTORS = '["operator-a","operator-b"]'` を設定して Core を起動します。設定変更時はCoreを再起動します。ライブラリでは`Store::with_management_actors`で同じ許可主体を設定できます。認証は規格どおり外部環境の責務で、Core profileのIPC credentialは信頼された呼び出し元だけに渡し、gatewayは認証済み主体をactorへ対応付けます。modeや任意のactor名の指定だけでは管理権限を得られません。管理経路では実行元を表す`run`を受け付けません。

Task の範囲・期限、Ticket の depends の変更と document.import は管理経路を使います。task.purge は reason を省略でき、削除操作として自動記録します。再送には同じ operation と request を指定し、同じ結果を返します。内容が異なる再送と、物理削除後に失効した操作は conflict になります。

update・delete・status.set・Runの操作は直前のgetまたはsnapshotからrevisionを取得してください。conflict時は最新のrecordを読み、変更内容を判断し直します。

| record | updateできるfield |
|---|---|
| Project | name |
| Task | title, criteria, deadline, resume, handoffs, knowledges（保管・管理用）, handoff（旧形式） |
| Ticket | depends, refs, artifacts, resume, knowledges |
| Job | result, artifacts, resume |
| Knowledge | content, status（active の項目だけ） |
| Worker | name |

completed・canceledのrecordは変更できません。Ticketのdependsは実行開始後に変更できません。patchの未指定fieldは維持します。deadline・resume・handoff・Job.resultをnullにするとfieldを除去し、空の配列は`[]`で指定します。

削除は論理削除です。配下のTask・Ticket・Jobがすべてcompletedまたはcanceledである必要があり、履歴・ID・dependsの参照は残します。Jobは所属Ticketと一緒に削除し、Runの個別削除はできません。Task・Ticketを削除してもProjectのKnowledgeは残ります。

### Taskの物理削除と容量回収

`task.purge`はTask自身と配下のTicket・Jobがすべてcompletedまたはcanceledで、有効なRunがない場合に使います。対象Taskと全Ticket・Job・Runを同じtransactionで物理削除します。他TaskのTicketからdepends・refs・Run.wait.targetで参照されている場合は、削除済みのTicketからの参照も含めて拒否します。ProjectのKnowledgeは削除対象に含みません。

```json
{"actor":["operator"],"operation":"example-task-purge","id":"<task-id>","revision":7}
```

履歴は対象名・日時・操作者・理由・状態変化などの要約を残し、criteria・instructions・resultなどの詳しい内容を除きます。要約の `record.title` は Task・Ticket・Job の題名を示し、Run の要約では親 Job の題名を示します。保持が必要な詳しい内容は、日々の作業でProjectのKnowledgeへ記録してください。対象の過去の再送request・responseは失効記録へ置き換え、古い再送による再作成を防ぎます。過去のIDは再利用しません。

responseの`value`は`id, deleted:true, physical:true, records, storage`です。`records`は削除したrecord数です。SQLiteではcommit後にVACUUMとWALの回収を試み、`storage`を成功時は`reclaimed`、回収未完了なら`pending`にします。`pending`でもデータの削除はcommit済みです。同じpurge操作の再送は削除を重ねず、容量回収を再試行します。容量回収の結果だけは再送時に変わる場合があります。PostgreSQLでは`reusable`を返し、削除領域はDB側の再利用対象になります。DBファイルを縮める処理は行いません。

既存の論理削除済みTaskも、`task.get`へ`include_deleted:true`を付けて最新revisionを取得すれば`task.purge`で整理できます。通常の一覧からは表示されません。物理削除後は`include_deleted:true`でもrecordを取得できず、要約履歴だけをtimelineから参照します。

Knowledge の理由・根拠は `content` 本文に記載します。誤字など意味を変えない訂正は現行の `active` 版を `knowledge.update` で更新します。内容の世代更新は原則として `knowledge.create` の `supersedes` に旧 ID を指定し、同じ Project の `active` 版を置換します。旧版は `supersed` となり、本文を保持します。置換済みの版は本文・状態・表示を更新できません。新版を採用する Ticket の `knowledges[]` は明示的に更新します。active な Knowledge は削除できません。

## Runとstatus

statusは`todo`・`doing`・`waiting`・`paused`・`blocked`・`completed`・`canceled`です。

`run.start` は `run: true` を指定して作成した Job の revision と実際の actor を受け取ります。Run の id は省略すると自動発行します。`run.finish` に返された Run の id・revision と result を渡し、Job の完了は `status.set` で記録します。

Job・Task の達成条件を満たしたら、`status.set` で `completed` を指定します。結果を記録する場合は `result` を指定でき、省略時は記録済みの結果を保持します。Jobは先行Jobとdependsを満たし、開始済みでactiveなRunが残っていない必要があります。Ticketは全Jobがcompletedまたはcanceledになるとcompletedへ集約され、Ticket自身のcanceledを優先します。Taskは少なくとも1つのTicketを持ち、全Ticketがcompletedまたはcanceledである必要があります。

| option | 扱い |
|---|---|
| release:true | pausedを解除する際に指定 |
| resolved:true | waiting・blockedの原因を解消したことを確認して指定 |
| result | Job・Task の完了時に任意で記録する結果 |
| mode: execution（省略可） | Run の有無にかかわらず担当 Worker が Ticket・Job を更新する。actor は [worker_id]。Task の最終確定は認可された主体が管理経路で行う |
| run | mode: execution で使う有効な Run。終了・失効した Run は使用不可 |
| retry_of | 再試行の元になった同じ Job の終了済み Run。任意 |

同じTicketの別Jobの同時実行、未完了のdependsを飛ばす開始、completed・canceledからの復帰を拒否します。同一Ticketで開いたRunは最大1件です。run.start・run.finish・run.waitのactorは`["<worker-id>"]`とし、担当 Worker と一致させます。

CoreはRunとDB内の更新権を管理します。外部processの起動・監視・OS上の停止は行いません。停止要求はevent・constraintsに記録されるため、実行側が実際の停止を確認して記録してください。

## 終了後の外部証拠

`job.accept_evidence`は実行終了後に届く承認などを取り込む専用経路です。`id, revision`は現在Job、`evidence_run, run_revision`はそのJobの閉じたRunを指します。`evidence`に待機条件・成果との照合内容を記録し、未解決waitがあれば`wait_met:true`を必須とします。`status`は`doing`・`todo`・`completed`です。判定結果を記録する場合は `result` を指定できます。担当 Worker（actor は [worker_id]）または許可された管理主体（mode=management）のみが使えます。管理経路にあるrun禁止は、この専用経路でも維持します。evidence_runは証拠の対象参照であり、旧Runによる実行権ではありません。

対象Ticketがpaused・blocked・終端、親Taskがpaused・終端、現在Jobがwaiting/doing以外、または有効Runが残る場合は取り込みを拒否します。照合済みのRun.wait.resolvedとJobの待機解除・完了、Ticketの集約、監査記録を同じtransactionで確定します。どのガードに失敗しても一切変更しません。Runのresult・endedは変更せず、終了済みRunの一般更新も引き続き拒否します。解決したwaitは依存グラフから外し、正式な履歴として保持します。

## TTJファイルの入出力

新規エクスポートの文書は `TTJ/1.2.0` です。文書・DB は現行のフィールド形式で用意します。旧 Task・Ticket・Job の `objective` は `title` へ手動で移してください。Knowledge の旧 `basis` と `applies_to` も手動で移行します。1.2.0 で追加したレコードやフィールドを利用するには、それらに対応したクライアントを使います。

`document.export`はoptionalの`project`（Project ID）または`tickets`（Ticket ID配列）で絞り、規格の4キーだけを持つTTJ文書を返します。単一Projectとルートtickets、その担当Workerを含めます。`document.import`には`mode:"management", actor, documents`を指定し、documentsにTTJ文書の配列を渡します。分割ファイルを結合して検証し、全レコードと履歴を一括保存します。既存の同一Workerは共有でき、ほかの既存IDの上書きは拒否します。Ticketファイルだけを追加する場合は対応Task・Workerを先に登録してください。

```sh
ttjcore export <project-id> --file combined.json
ttjcore export <project-id> --directory exported
ttjcore import --file exported/project.json --file exported/tickets/<ticket-id>.json --actor '["operator"]' --reason 'Import verified records'
```

分割時は`project.json`と`tickets/<ticket-id>.json`を出力します。出力先は空のディレクトリに限り、非空の出力先・同時書き込みを拒否するため、既存Ticketファイルと新しいスナップショットを混在させません。exportは単一のDBスナップショットを読みます。論理削除済み・別Project・選択外など、文書に含まれない完了依存先を持つ場合は明示的に拒否します。

Job内のRun.waitはpaused中も保存し、importで未解決待機ガードを復元します。pausedの背後に隠れたTask待機・障害など、規格の4キーと既存フィールドでは復元不能なガードがある場合、exportは情報を落とした成功を返さず拒否します。元データ側で保持中の制約を解消するか、復元可能な状態へ戻してから再度exportします。新たな制御フィールドをTTJ JSONへ追加しません。

未終了Runのimportでは、現在Jobへの所属・全先行Jobの終端・dependsの全完了・担当 Workerを検証します。paused/waiting/blockedの既存試行の復元は許可しますが、そのまま新しい実行を開始することはできません。再開時には残存ガードと安全確認を評価します。空配列は省略し、読み込み時は空配列へ戻します。Task.project・Task.tickets・Runの逆参照を出力しません。`project.snapshot`はUI用のwrapper・timeline・依存先を含む参照APIで、ファイル保存にはdocument.exportを使います。1.0.0のDBとJSONは自動変換せず、異なるprotocolとして拒否します。

`run.wait`のparamsは`actor, id, revision, wait`です。waitは単一オブジェクトで、更新で省略した内部フィールドは維持し、target・condition・since・resume_point・timeout・resolvedを保持します。別Ticketの完了待ちはtargetにTicket IDを指定します。未解決の待機はpaused・blocked中もdependsと同じグラフで循環検証し、resolved日時のある待機は履歴に残して循環辺から除きます。待機解除前にRunが終了した場合はjob.accept_evidenceで確認可能な応答を取り込みます。終了済みRunをrun.waitや実行元run指定で直接更新することはできません。

Ticket中止ではstatus.setにcancel_reasonが必須です。Task・Job の中止では reason を指定します。Task 中止の理由は子 Ticket の cancel_reason にも記録します。中止は未終端の子孫へ反映し、有効Runにresult=canceledを記録して閉じ、停止要求を残します。後続の開始には実行側による停止・安全確認が必要です。

## Event

最小作業単位は Job とし、進捗率・進捗メッセージ・現在作業の別入力は設けません。`run.progress` は受け付けません。現在 Job を含む原子的な参照には `ticket.snapshot` を使います。表示・通知は Job の状態と作業定義から生成します。[監視と通知](../../../docs/progress-notifications.md)を参照してください。

LLMやagentはCoreから直接eventを取得します。UIを経由しません。

| method | 動作 |
|---|---|
| events.list | cursorより後のeventを即時取得 |
| events.wait | eventまたはtimeout_msまで待機。既定20秒、最大25秒 |
| events.subscribe | rpc・IPC接続を維持し、ttj.changed notificationを受信 |

optionalのprojectで絞り込めます。cursor省略時は現在位置から開始します。返されたcursorはProjectの絞り込みにかかわらず全体の位置です。そのまま次の取得に渡してください。timeout時はeventsが空になります。

```json
{"jsonrpc":"2.0","protocol":"TTJ/1.2.0","id":"watch-1","method":"events.subscribe","params":{"project":"<project-id>","cursor":0}}
```

最初のresponseに未取得のeventを返し、その後は同じ接続へnotificationを送ります。

```json
{"jsonrpc":"2.0","protocol":"TTJ/1.2.0","method":"ttj.changed","params":{"cursor":42,"events":[{"id":42,"project":"<project-id>","target":"<job-id>","event":"status.changed","operation":"example-complete","revision":3,"timestamp":"2026-01-01T00:00:00Z","status":"completed"}]}}
```

eventはcommit済みの履歴を参照します。同じoperationの再送では新しいeventを作りません。切断後は最後に受け取ったcursorから再接続します。クライアントはevents.waitまたはevents.subscribeで変更を監視し、必要に応じてsnapshotを更新します。

eventの種類は`record.created`・`record.updated`・`record.deleted`・`status.changed`・`record.imported`・`run.wait_resolved`・`evidence.accepted`・`run.wait_changed`・`run.started`・`run.finished`・`execution.stop_requested`・`knowledge.superseded`です。eventは変更の概要なので、詳細はgetまたはsnapshotで取得します。Runへのexecution.stop_requestedを受けた場合は、run.getのconstraintsにあるstop_requestedを確認し、実行側で停止に対応してください。

実行するagentはrun.start・run.finish・status.setで状態を記録します。CoreはCodex・Claude Codeのprocessを自動で検出・操作しません。

## Display

create・updateのトップレベルにdisplayを指定できます。summaryはカードの概要、iconは任意のicon keyです。ticket.createの各Job定義にもdisplay.iconを指定できます。TTJのrecord本体から分離して保存し、wrapperのdisplayと履歴に返します。

```json
{"mode":"management","actor":["operator"],"reason":"summaryを更新する","operation":"example-display-update","id":"<ticket-id>","revision":1,"patch":{},"display":{"summary":"案内を確認する"}}
```

## Error

| code | 意味 |
|---|---|
| -32700 | JSONを解釈できない |
| -32600 | JSON-RPC requestが不正 |
| -32601 | methodが存在しない |
| -32602 | fieldまたはprotocolが不正 |
| -32004 | recordが見つからない |
| -32009 | revisionまたはoperationのconflict |
| -32010 | TTJの規則による拒否 |
| -32000 | DB操作の失敗 |
| -32001 | IPC認証の失敗 |

CLIのcallはRPC error時にexit code 2、起動・接続などの失敗時に1を返します。
