# Bashでの操作例

TTJ 2.0.0対応の`ttjcore`と、JSON処理用の`jq`をPATHに置き、新しいBashで順に実行します。専用の一時profileでProjectを作成し、名前の変更から作業完了まで確認します。

```bash
# サンプル専用のSQLiteを使ってCoreを起動する
set -euo pipefail
sample_home=$(mktemp -d)
unset TTJCORE_DATABASE_URL
ttjcore --home "$sample_home" ensure

# JSON応答の取り出し・管理操作の共通パラメータ・参照を補助関数にまとめる
ttj() {
  ttjcore --home "$sample_home" call "$1" --params "$2" \
    | jq -ce '.result | if has("value") then .value else . end'
}
ttj_edit() {
  ttj "$1" "$(jq -c '. + {actor:["sample-owner"],reason:"サンプル操作"}' <<< "$2")"
}
ttj_get() { ttj "$1.get" "$(jq -cn --arg id "$2" '{id:$id}')"; }

# 作業担当のWorkerを登録する
worker=$(ttj_edit worker.create '{"record":{"name":"サンプル担当者"}}')

# Project・目標のTask・担当WorkerとJobを固定したTicketを作成する
project=$(ttj_edit project.create '{"record":{"name":"CLIサンプル"}}')
project_id=$(jq -er '.record.id' <<< "$project")
task=$(ttj_edit task.create "$(jq -cn --arg id "$project_id" \
  '{parent:$id,record:{title:"Project名を変更して確認する",criteria:["変更後の名前を取得できる"]}}')")
ticket=$(ttj_edit ticket.create "$(jq -cn --argjson t "$task" --argjson w "$worker" \
  '{record:{task:$t.record.id,worker:$w.record.id,title:"Project名の更新と確認",
    jobs:[{title:"Project名の確認",criteria:["名前がCLIサンプル（確認済み）である"]}]}}')")
job_id=$(jq -er '.record.jobs[0].id' <<< "$ticket")

# 現在JobのRunを、固定されたWorkerとして開始する
job=$(ttj_get job "$job_id")
execution=$(jq -cn --argjson w "$worker" \
  '{actor:[$w.record.id],reason:"Project名の確認"}')
run=$(ttj run.start "$(jq -cn --argjson common "$execution" --argjson j "$job" \
  '$common + {job:$j.record.id,revision:$j.revision}')" | jq -ce '.run')

# 最新revisionでProject名を更新し、取得結果を検証する
project=$(ttj_get project "$project_id")
ttj_edit project.update "$(jq -cn --argjson p "$project" \
  '{id:$p.record.id,revision:$p.revision,patch:{name:"CLIサンプル（確認済み）"}}')" >/dev/null
project=$(ttj_get project "$project_id")
jq -e '.record.name == "CLIサンプル（確認済み）"' <<< "$project"
jq '.record | {id,name}' <<< "$project"

# Runを終了する。この操作だけではJobは完了しない
run=$(ttj_get run "$(jq -er '.record.id' <<< "$run")")
ttj run.finish "$(jq -cn --argjson common "$execution" --argjson r "$run" \
  '$common + {id:$r.record.id,revision:$r.revision,result:"succeeded"}')" >/dev/null

# Job→Taskの順に完了を確定する。TicketはJob完了時に自動で完了する
for row in "$job" "$task"; do
  row=$(ttj_get "$(jq -r '.kind' <<< "$row")" "$(jq -er '.record.id' <<< "$row")")
  ttj status.set "$(jq -cn --argjson common "$execution" --argjson r "$row" \
    '$common + {id:$r.record.id,revision:$r.revision,status:"completed",
      result:"project.getで名前がCLIサンプル（確認済み）であることを確認した"}')" >/dev/null
done

# Task・Ticket・Jobがすべてcompletedであることを表示し、サンプルのCoreを停止する
snapshot=$(ttj project.snapshot "$(jq -cn --arg id "$project_id" '{id:$id}')")
jq -r '.tasks[0] | [.task.record,.tickets[0].ticket.record,.tickets[0].jobs[0].record][]
  | [.id,.status] | @tsv' <<< "$snapshot"
ttjcore --home "$sample_home" work board "$project_id" --json
ttjcore --home "$sample_home" stop
```

既存のprofileは変更せず、記録は`$sample_home`内のSQLiteに残ります。`ttj`は参照結果の`result`と更新結果の`result.value`を取り出します。各methodの詳細は[protocol](../skills/ttjcore/references/protocol.md)を参照してください。
