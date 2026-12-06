use sea_orm::{
    ActiveValue::Set, ConnectionTrait, Database, DbBackend, EntityTrait, Statement,
    TransactionTrait,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};
use ttjcore::{
    entity::{history, record},
    ipc,
    store::Store,
};

const PROJECT: &str = "pj-abcdef-1";
const TASK: &str = "tsk-abcdef-1";
const TICKET: &str = "tkt-abcdef-1";
const JOB: &str = "job-abcdef-1";
const WORKER: &str = "wkr-abcdef001";

async fn call(db: &Store, method: &str, params: Value) -> Value {
    db.call(method, params)
        .await
        .unwrap_or_else(|error| panic!("{method}: {error:?}"))
}

async fn change(db: &Store, method: &str, mut params: Value) -> Value {
    params["actor"] = json!([WORKER]);
    call(db, method, params).await["value"].clone()
}

async fn seed_project(db: &Store) {
    change(
        db,
        "worker.create",
        json!({"record":{"id":WORKER,"name":"Worker"}}),
    )
    .await;
    change(
        db,
        "project.create",
        json!({"record":{"id":PROJECT,"name":"Project"}}),
    )
    .await;
}

async fn seed_work(db: &Store) {
    seed_project(db).await;
    change(
        db,
        "task.create",
        json!({"parent":PROJECT,"record":{
            "id":TASK,"title":"Verify sources","criteria":["Checks pass"]
        }}),
    )
    .await;
    change(
        db,
        "ticket.create",
        json!({"record":{
            "id":TICKET,"task":TASK,"worker":WORKER,"title":"Check source path",
            "paths":["src/main.rs"],
            "jobs":[{"id":JOB,"title":"Test sources","criteria":["Checks pass"]},
                {"id":"job-abcdef-2","title":"Review evidence","criteria":["Reviewed"],
                 "instructions":"Peer instructions ".repeat(600)}]
        }}),
    )
    .await;
}

fn seeded_row(kind: &str, id: &str, parent: &str, body: Value) -> record::ActiveModel {
    record::ActiveModel {
        id: Set(id.to_owned()),
        kind: Set(kind.to_owned()),
        parent: Set(Some(parent.to_owned())),
        body: Set(body),
        revision: Set(1),
        started: Set(true),
        deleted: Set(false),
        active: Set(false),
        flags: Set(json!({})),
    }
}

async fn seed_scale(db: &Store) {
    let tx = db.db.begin().await.unwrap();
    let mut rows = Vec::new();
    for index in 0..300 {
        let task = format!("tsk-closed-{index}");
        let ticket = format!("tkt-closed-{index}");
        rows.push(seeded_row(
            "task",
            &task,
            PROJECT,
            json!({"id":task,"title":"Completed task","status":"completed"}),
        ));
        rows.push(seeded_row(
            "ticket",
            &ticket,
            &task,
            json!({"id":ticket,"title":"Completed ticket","status":"completed"}),
        ));
        for job_index in 0..2 {
            let job = format!("job-closed-{index}-{job_index}");
            rows.push(seeded_row(
                "job",
                &job,
                &ticket,
                json!({"id":job,"title":"Completed job","status":"completed",
                    "instructions":"Archived details ".repeat(100)}),
            ));
        }
    }
    for batch in rows.chunks(100) {
        record::Entity::insert_many(batch.to_vec())
            .exec_without_returning(&tx)
            .await
            .unwrap();
    }
    for batch in 0..30 {
        let events = (batch * 100..(batch + 1) * 100).map(|index| history::ActiveModel {
            project: Set(PROJECT.into()),
            target: Set(format!("job-closed-{}-{}", index % 300, index % 2)),
            operation: Set(format!("seed-{index}")),
            event: Set("status.changed".into()),
            revision: Set(2),
            actor: Set(json!([WORKER])),
            timestamp: Set("2026-01-01T00:00:00Z".into()),
            reason: Set(String::new()),
            before: Set(None),
            after: Set(Some(json!({"kind":"job","record":{"status":"completed"}}))),
            ..Default::default()
        });
        history::Entity::insert_many(events)
            .exec_without_returning(&tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn scoped_read_budgets_sql_indexes_and_keyset_pagination() {
    let db = Store::connect("sqlite::memory:", true).await.unwrap();
    seed_work(&db).await;
    let initial = call(&db, "timeline.list", json!({"project":PROJECT})).await;
    seed_scale(&db).await;
    let start = Instant::now();
    let brief = call(&db, "ticket.brief", json!({"id":TICKET})).await;
    let elapsed = start.elapsed();
    let brief_bytes = serde_json::to_vec(&brief).unwrap().len();
    assert!(brief_bytes <= 4096, "{brief_bytes} bytes");
    assert!(elapsed < Duration::from_millis(500), "{elapsed:?}");
    assert_eq!(
        brief["ticket"]["record"]["jobs"][1],
        json!({
            "id":"job-abcdef-2","title":"Review evidence","status":"todo"
        })
    );
    assert_eq!(brief["job"]["display"]["icon"], "test");
    assert!(brief["job"]["constraints"].get("display").is_none());
    assert!(brief["job"]["record"].get("runs").is_none());
    assert_eq!(
        brief,
        call(&db, "ticket.snapshot", json!({"id":TICKET,"compact":true})).await
    );

    let board_start = Instant::now();
    let board = call(&db, "project.board", json!({"id":PROJECT})).await;
    assert!(board_start.elapsed() < Duration::from_millis(500));
    let board_bytes = serde_json::to_vec(&board).unwrap().len();
    assert!(board_bytes <= 16 * 1024, "{board_bytes} bytes");
    assert_eq!(board["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(board["completed"], 300);
    assert_eq!(board["canceled"], 0);
    assert!(board.get("timeline").is_none());
    assert!(board["project"]["record"].get("tasks").is_none());
    eprintln!("brief {brief_bytes} bytes in {elapsed:?}, board {board_bytes} bytes");

    let mut before = Value::Null;
    let mut seen = BTreeSet::new();
    loop {
        let page = call(
            &db,
            "timeline.list",
            json!({"project":PROJECT,"limit":137,"before_cursor":before}),
        )
        .await;
        let rows = page["items"].as_array().unwrap();
        assert!(rows.len() <= 137);
        for row in rows {
            let id = row["id"].as_i64().unwrap();
            assert!(before.as_i64().is_none_or(|cursor| id < cursor));
            assert!(seen.insert(id));
        }
        if page["has_more"] == false {
            assert!(page["next_cursor"].is_null());
            break;
        }
        assert_eq!(page["next_cursor"], rows.last().unwrap()["id"]);
        before = page["next_cursor"].clone();
    }
    assert_eq!(seen.len(), 3000 + initial.as_array().unwrap().len());
    let default = call(
        &db,
        "timeline.list",
        json!({"project":PROJECT,"paginated":true}),
    )
    .await;
    assert_eq!(default["items"].as_array().unwrap().len(), 50);
    let capped = call(&db, "timeline.list", json!({"project":PROJECT,"limit":999})).await;
    assert_eq!(capped["items"].as_array().unwrap().len(), 200);
    let snapshot = call(
        &db,
        "project.snapshot",
        json!({"id":PROJECT,"include_timeline":false}),
    )
    .await;
    assert!(snapshot.get("timeline").is_none());
    assert!(snapshot["project"]["record"].get("tasks").is_none());
    let snapshot = call(
        &db,
        "project.snapshot",
        json!({"id":PROJECT,"timeline_limit":2}),
    )
    .await;
    assert_eq!(snapshot["timeline"].as_array().unwrap().len(), 2);

    let first = call(
        &db,
        "ticket.list",
        json!({"project":PROJECT,"status":["completed"],"summary":true,"limit":5}),
    )
    .await;
    assert_eq!(first["items"].as_array().unwrap().len(), 5);
    assert!(first["items"][0]["record"].get("jobs").is_none());
    let second = call(
        &db,
        "ticket.list",
        json!({"project":PROJECT,"status":"completed","summary":true,
        "limit":5,"cursor":first["next_cursor"]}),
    )
    .await;
    assert_ne!(
        first["items"][0]["record"]["id"],
        second["items"][0]["record"]["id"]
    );
    let active = call(
        &db,
        "ticket.list",
        json!({"project":PROJECT,"active":true,"summary":true}),
    )
    .await;
    assert_eq!(active["items"].as_array().unwrap().len(), 1);

    for (sql, index) in [
        (
            "SELECT * FROM ttj_records WHERE kind='job' AND parent='tkt-abcdef-1' AND deleted=false ORDER BY id LIMIT 20",
            "ttj_records_kind_parent_deleted_id",
        ),
        (
            "SELECT * FROM ttj_history WHERE project='pj-abcdef-1' AND id < 3000 ORDER BY id DESC LIMIT 51",
            "ttj_history_project_id",
        ),
        (
            "SELECT * FROM ttj_history WHERE target='job-abcdef-1' ORDER BY id DESC LIMIT 1",
            "ttj_history_target_id",
        ),
        (
            "SELECT * FROM ttj_records WHERE kind='task' AND parent='pj-abcdef-1' AND deleted=false AND json_extract(body, '$.status')='completed'",
            "ttj_records_kind_parent_status",
        ),
        (
            "SELECT * FROM ttj_records WHERE parent='pj-abcdef-1' AND kind='task' AND deleted=false AND (coalesce(json_extract(body, '$.status'), '') NOT IN ('completed', 'canceled')) = true ORDER BY id",
            "ttj_records_active_tasks",
        ),
    ] {
        let plan = db
            .db
            .query_all(Statement::from_string(
                DbBackend::Sqlite,
                format!("EXPLAIN QUERY PLAN {sql}"),
            ))
            .await
            .unwrap();
        let details: Vec<_> = plan
            .iter()
            .map(|row| row.try_get::<String>("", "detail").unwrap())
            .collect();
        assert!(
            details.iter().any(|detail| detail.contains(index)),
            "{details:?}"
        );
    }
}

async fn finding_and_icons(db: &Store) {
    let other = "tkt-abcdef-2";
    change(
        db,
        "ticket.create",
        json!({"record":{"id":other,"task":TASK,"worker":WORKER,"title":"Follow up",
        "jobs":[{"title":"Check","criteria":["Verified"]}]}}),
    )
    .await;
    let first = change(db, "finding.report", json!({
        "project":PROJECT,"kind":"issue","summary":" Missing   test ","tickets":[TICKET],"paths":["./src\\main.rs","src/main.rs"]
    })).await;
    assert_eq!(first["duplicate"], false);
    let id = &first["finding"]["record"]["id"];
    assert!(id.as_str().unwrap().starts_with("fnd-"));
    let second = change(db, "finding.report", json!({
        "project":PROJECT,"kind":"issue","summary":"missing test","paths":["src/main.rs"],"tickets":[other]
    })).await;
    assert_eq!(second["duplicate"], true);
    assert_eq!(second["finding"]["record"]["id"], *id);
    assert_eq!(second["finding"]["record"]["count"], 2);
    assert_eq!(
        second["finding"]["record"]["tickets"],
        json!([TICKET, other])
    );
    let repeated = change(db, "finding.report", json!({
        "project":PROJECT,"kind":"issue","summary":"missing test","paths":["src/main.rs","src/main.rs"],"tickets":[TICKET]
    })).await;
    assert_eq!(repeated["finding"]["record"]["count"], 3);
    assert_eq!(
        repeated["finding"]["record"]["tickets"],
        json!([TICKET, other])
    );
    let known = call(
        db,
        "finding.list",
        json!({"project":PROJECT,"path":"src/main.rs","status":"open"}),
    )
    .await;
    assert_eq!(known["items"].as_array().unwrap().len(), 1);

    change(
        db,
        "finding.triage",
        json!({"id":id,"revision":repeated["finding"]["revision"],
        "status":"deferred","reason":"Follow-up"}),
    )
    .await;
    assert_eq!(
        call(db, "finding.get", json!({"id":id})).await["record"]["status"],
        "deferred"
    );
    change(
        db,
        "finding.report",
        json!({"project":PROJECT,"kind":"proposal","summary":"Another path",
        "paths":["src/unrelated.rs"]}),
    )
    .await;
    change(
        db,
        "icons.upsert",
        json!({"key":"build-log","label":"Profile icon"}),
    )
    .await;
    change(
        db,
        "icons.upsert",
        json!({"project":PROJECT,"key":"build-log","label":"Build log",
        "asset":"https://example.com/icon.png"}),
    )
    .await;
    let catalog = call(db, "icons.list", json!({"project":PROJECT})).await;
    assert_eq!(catalog["standard"].as_array().unwrap().len(), 10);
    assert_eq!(catalog["custom"][0]["label"], "Build log");
    let pathless = change(
        db,
        "finding.report",
        json!({"project":PROJECT,"kind":"proposal","summary":"Pathless"}),
    )
    .await;
    let related = change(
        db,
        "finding.report",
        json!({"project":PROJECT,"kind":"issue","summary":"Related ticket",
        "paths":["external/report"],"tickets":[TICKET]}),
    )
    .await;
    let compact = call(db, "ticket.brief", json!({"id":TICKET})).await;
    let ids: BTreeSet<_> = compact["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        BTreeSet::from([
            id.as_str().unwrap(),
            pathless["finding"]["record"]["id"].as_str().unwrap(),
            related["finding"]["record"]["id"].as_str().unwrap()
        ])
    );
    let deferred = call(db, "ticket.brief", json!({"id":TICKET,"status":"deferred"})).await;
    assert_eq!(deferred["findings"].as_array().unwrap().len(), 1);
    assert_eq!(deferred["findings"][0]["id"], *id);
    assert_eq!(compact["icons"], json!(["build-log"]));
    change(
        db,
        "icons.delete",
        json!({"project":PROJECT,"key":"build-log"}),
    )
    .await;
    assert_eq!(
        call(db, "icons.list", json!({"project":PROJECT})).await["custom"][0]["label"],
        "Profile icon"
    );
}

#[tokio::test]
async fn findings_deduplicate_scope_and_icon_catalog_overrides_profile() {
    let db = Store::connect("sqlite::memory:", true).await.unwrap();
    seed_work(&db).await;
    finding_and_icons(&db).await;
}

async fn artifacts_and_watches(db: &Store) {
    let artifact = json!({"title":"Full report","uri":"reports/result.txt","kind":"file","summary":"Verification report"});
    let deliverable = change(db, "artifact.create", json!({"parent":PROJECT,
        "record":{"title":"Deliverable","kind":"file","uri":"output.txt","summary":"Final output","task":TASK}})).await;
    let task = call(db, "task.get", json!({"id":TASK})).await;
    change(
        db,
        "task.update",
        json!({"id":TASK,"revision":task["revision"],
        "patch":{"artifacts":[deliverable["record"]["id"]]}}),
    )
    .await;
    let declared = change(
        db,
        "watch.upsert",
        json!({"project":PROJECT,"kind":"shell","target":"lint",
        "job":JOB, "meta":{"owner":"observer"}}),
    )
    .await;
    let job = call(db, "job.get", json!({"id":JOB})).await;
    let run = change(
        db,
        "run.start",
        json!({"job":JOB,"revision":job["revision"]}),
    )
    .await;
    let run = change(db, "run.wait", json!({"id":run["run"]["record"]["id"],"revision":run["run"]["revision"],
        "wait":{"watch":{"kind":"github_pr","target":"example/repo#42","url":"https://example.com/pr/42",
            "match":{"merged":true},"key":"pr-42"}}})).await;
    let board = call(db, "project.board", json!({"id":PROJECT})).await;
    assert_eq!(board["watches"].as_array().unwrap().len(), 2);
    assert!(
        board["watches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|watch| watch["source"] == "run_wait" && watch["kind"] == "github_pr")
    );
    assert_eq!(
        call(
            db,
            "watch.list",
            json!({"ticket":TICKET,"kind":"github_pr","limit":1})
        )
        .await["items"][0]["target"],
        "example/repo#42"
    );
    let brief = call(db, "ticket.brief", json!({"id":JOB})).await;
    assert_eq!(brief["run"]["record"]["id"], run["record"]["id"]);
    assert!(brief["job"]["record"].get("runs").is_none());
    change(db, "watch.clear", json!({"id":declared["id"]})).await;
    let resolved = change(
        db,
        "run.wait",
        json!({"id":run["record"]["id"],"revision":run["revision"],
        "wait":{"resolved":"2026-04-01T12:00:00Z"}}),
    )
    .await;
    change(
        db,
        "run.finish",
        json!({"id":resolved["record"]["id"],"revision":resolved["revision"],"result":"Succeeded"}),
    )
    .await;
    let job = call(db, "job.get", json!({"id":JOB})).await;
    assert!(
        db.call(
            "status.set",
            json!({"actor":[WORKER],"id":JOB,"revision":job["revision"],
        "status":"completed","result":"Should roll back","evidence":[artifact],
        "complete_task":true})
        )
        .await
        .is_err()
    );
    assert_eq!(call(db, "job.get", json!({"id":JOB})).await, job);
    assert_eq!(
        call(db, "artifact.list", json!({"parent":PROJECT})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let completed = change(db, "status.set", json!({"id":JOB,"revision":job["revision"],"status":"completed",
        "result":"Checks passed. See reports/result.txt","evidence":[artifact,deliverable["record"]["id"]]})).await;
    let evidence = &completed["record"]["evidence"];
    assert_eq!(evidence.as_array().unwrap().len(), 2);
    assert_eq!(evidence[1], deliverable["record"]["id"]);
    let report = call(db, "artifact.get", json!({"id":evidence[0]})).await;
    assert_eq!(report["record"]["uri"], "reports/result.txt");
    assert_eq!(report["record"]["job"], JOB);
    assert_eq!(
        completed["record"]["result"],
        "Checks passed. See reports/result.txt"
    );
    let board = call(db, "project.board", json!({"id":PROJECT})).await;
    assert_eq!(board["watches"], json!([]));
    assert_eq!(
        board["tasks"][0]["task"]["record"]["artifacts"],
        json!([deliverable["record"]["id"]])
    );
    let exported = call(db, "document.export", json!({"project":PROJECT})).await;
    assert_eq!(exported["tickets"][0]["jobs"][0]["evidence"], *evidence);
    assert_eq!(
        exported["project"]["artifacts"].as_array().unwrap().len(),
        2
    );
    let restored = Store::connect("sqlite::memory:", true).await.unwrap();
    change(
        &restored,
        "document.import",
        json!({"documents":[exported]}),
    )
    .await;
    assert_eq!(
        call(&restored, "document.export", json!({"project":PROJECT})).await,
        exported
    );
    assert_eq!(
        exported["tickets"][0]["jobs"][0]["runs"][0]["wait"]["watch"]["key"],
        "pr-42"
    );
    let replacement = change(db, "artifact.create", json!({"parent":PROJECT,
        "record":{"title":"Second report","kind":"report","uri":"report-v2.txt","summary":"Revised verification",
            "prev":report["record"]["id"]}})).await;
    assert_eq!(replacement["record"]["status"], "active");
    assert_eq!(
        call(db, "artifact.get", json!({"id":report["record"]["id"]})).await["record"]["status"],
        "replaced"
    );
}

#[tokio::test]
async fn status_saves_artifacts_and_board_includes_unresolved_watches() {
    let db = Store::connect("sqlite::memory:", true).await.unwrap();
    seed_work(&db).await;
    artifacts_and_watches(&db).await;
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL database"]
async fn postgres_efficiency_extensions() {
    let url = std::env::var("TTJCORE_TEST_POSTGRES_URL").expect("Set TTJCORE_TEST_POSTGRES_URL");
    let connection = Database::connect(&url).await.unwrap();
    let schema = format!("ttj_guardrails_{}", uuid::Uuid::new_v4().simple());
    connection
        .execute_unprepared(&format!("CREATE SCHEMA {schema}"))
        .await
        .unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped_url = format!("{url}{separator}options[search_path]={schema}");
    let db = Store::connect(&scoped_url, true).await.unwrap();
    seed_work(&db).await;
    finding_and_icons(&db).await;
    call(&db, "timeline.list", json!({"project":PROJECT,"limit":2})).await;
    artifacts_and_watches(&db).await;
    db.db.close().await.unwrap();
    connection
        .execute_unprepared(&format!("DROP SCHEMA {schema} CASCADE"))
        .await
        .unwrap();
}

struct IpcProfile {
    home: PathBuf,
    server: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Drop for IpcProfile {
    fn drop(&mut self) {
        self.server.abort();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl IpcProfile {
    async fn run(&self, args: &[&str]) -> Value {
        let home = self.home.clone();
        let json_output = args.contains(&"--json");
        let args: Vec<_> = args.iter().map(|arg| arg.to_string()).collect();
        let output = tokio::task::spawn_blocking(move || {
            Command::new(env!("CARGO_BIN_EXE_ttjcore"))
                .arg("--home")
                .arg(home)
                .args(args)
                .output()
                .unwrap()
        })
        .await
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if json_output {
            serde_json::from_slice(&output.stdout).unwrap()
        } else {
            json!(String::from_utf8(output.stdout).unwrap())
        }
    }
}

#[tokio::test]
async fn cli_workflow_saves_result_and_artifacts_together() {
    let db = Arc::new(Store::connect("sqlite::memory:", true).await.unwrap());
    seed_project(&db).await;
    #[cfg(unix)]
    let root = std::path::PathBuf::from("/tmp");
    #[cfg(windows)]
    let root = std::env::temp_dir();
    let home = root.join(format!("ttj-guard-{}", uuid::Uuid::new_v4()));
    let profile = IpcProfile {
        server: tokio::spawn(ipc::serve(Arc::clone(&db), home.clone())),
        home,
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        while !profile.home.join("connection.json").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let brief = profile
        .run(&[
            "work",
            "quick-start",
            "--project",
            PROJECT,
            "--worker",
            WORKER,
            "--title",
            "Test quote \" support",
            "--criteria",
            "First",
            "--criteria",
            "Second",
            "--exclusion",
            "No extras",
            "--permission",
            "Read sources",
            "--noask",
            "--json",
        ])
        .await;
    let job = brief["job"]["record"]["id"].as_str().unwrap();
    let ticket = brief["ticket"]["record"]["id"].as_str().unwrap();
    assert_eq!(brief["job"]["record"]["status"], "doing");
    assert_eq!(
        brief["ticket"]["record"]["permissions"],
        json!(["Read sources"])
    );
    assert_eq!(brief["ticket"]["record"]["noask"], true);
    assert!(
        profile
            .run(&["work", "brief", ticket])
            .await
            .as_str()
            .unwrap()
            .contains("job criteria Second")
    );
    assert_eq!(
        profile
            .run(&["work", "list", "--project", PROJECT, "--active", "--json"])
            .await["items"][0]["record"]["id"],
        ticket
    );
    assert_eq!(
        profile
            .run(&["work", "start", ticket, "--actor", WORKER, "--json"])
            .await["job"]["record"]["status"],
        "doing"
    );
    assert_eq!(
        profile
            .run(&[
                "finding",
                "report",
                "--project",
                PROJECT,
                "--actor",
                WORKER,
                "--kind",
                "proposal",
                "--summary",
                "Follow up",
                "--path",
                "src",
                "--ticket",
                ticket,
                "--json"
            ])
            .await["duplicate"],
        false
    );
    assert_eq!(
        profile
            .run(&[
                "finding",
                "list",
                "--project",
                PROJECT,
                "--status",
                "open",
                "--json"
            ])
            .await["items"][0]["record"]["summary"],
        "Follow up"
    );
    assert_eq!(
        profile
            .run(&["icons", "list", "--project", PROJECT, "--json"])
            .await["standard"][0],
        "plan"
    );
    assert_eq!(
        profile
            .run(&["watch", "list", "--project", PROJECT, "--active", "--json"])
            .await["items"],
        json!([])
    );
    let done = profile
        .run(&[
            "work",
            "done",
            job,
            "--actor",
            WORKER,
            "--result",
            "Both succeeded",
            "--artifact",
            "output.txt",
            "--artifact",
            "output.txt",
            "--json",
        ])
        .await;
    assert_eq!(done["record"]["result"], "Both succeeded");
    let evidence = done["record"]["evidence"].as_array().unwrap();
    assert_eq!(evidence.len(), 1);
    assert_eq!(
        call(&db, "artifact.get", json!({"id":evidence[0]})).await["record"]["uri"],
        "output.txt"
    );
    profile
        .run(&[
            "work",
            "done",
            job,
            "--actor",
            WORKER,
            "--result",
            "Both succeeded",
            "--complete-task",
        ])
        .await;
    assert_eq!(
        call(&db, "project.board", json!({"id":PROJECT})).await["completed"],
        1
    );
    let second = profile
        .run(&[
            "work",
            "quick-start",
            "--project",
            PROJECT,
            "--worker",
            WORKER,
            "--title",
            "New job",
            "--criteria",
            "Approval",
            "--json",
        ])
        .await;
    let blocked = profile
        .run(&[
            "work",
            "block",
            second["job"]["record"]["id"].as_str().unwrap(),
            "--actor",
            WORKER,
            "--kind",
            "ambiguity",
            "--reason",
            "Approval needed",
            "--resume",
            "Verify the approved folder",
            "--json",
        ])
        .await;
    assert_eq!(blocked["record"]["status"], "blocked");
    assert_eq!(blocked["record"]["block"], "ambiguity");
    assert_eq!(blocked["record"]["resume"], "Verify the approved folder");
}

#[tokio::test]
async fn read_indexes_are_installed_for_an_existing_sqlite_database() {
    let path = std::env::temp_dir().join(format!("ttj-index-{}.sqlite3", uuid::Uuid::new_v4()));
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let db = Store::connect(&url, true).await.unwrap();
    seed_project(&db).await;
    db.db
        .execute_unprepared("DROP INDEX ttj_history_project_id")
        .await
        .unwrap();
    db.db.close().await.unwrap();

    let db = Store::connect(&url, false).await.unwrap();
    let indexes = db.db.query_all(Statement::from_string(DbBackend::Sqlite,
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'ttj_history_project_id'".to_owned())).await.unwrap();
    assert_eq!(indexes.len(), 1);
    assert_eq!(
        call(&db, "timeline.list", json!({"project":PROJECT,"limit":5})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    db.db.close().await.unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn skill_fits_on_one_page() {
    let bytes = include_bytes!("../skills/ttjcore/SKILL.md").len();
    assert!(bytes <= 2560, "SKILL.md is {bytes} bytes");
}

#[tokio::test]
async fn block_and_handoff_follow_the_ticket_lifecycle() {
    let db = Store::connect("sqlite::memory:", true).await.unwrap();
    seed_work(&db).await;
    let ticket = call(&db, "ticket.get", json!({"id":TICKET})).await;
    change(
        &db,
        "handoff.set",
        json!({"id":TICKET,"revision":ticket["revision"],"content":"Verify the checklist"}),
    )
    .await;
    for (kind, id) in [("job", JOB), ("ticket", TICKET)] {
        let get = format!("{kind}.get");
        let initial = call(&db, &get, json!({"id":id})).await;
        for block in [None, Some("unknown")] {
            let mut params =
                json!({"actor":[WORKER],"id":id,"revision":initial["revision"],"status":"blocked"});
            if let Some(block) = block {
                params["block"] = json!(block);
            }
            assert!(db.call("status.set", params).await.is_err());
        }
        for block in ["ambiguity", "defect", "dependency", "external"] {
            let row = call(&db, &get, json!({"id":id})).await;
            let blocked = change(
                &db,
                "status.set",
                json!({"id":id,"revision":row["revision"],"status":"blocked","block":block}),
            )
            .await;
            assert_eq!(blocked["record"]["block"], block);
            let brief = call(&db, "ticket.brief", json!({"id":JOB})).await;
            assert_eq!(brief["ticket"]["record"]["block"], block);
            assert_eq!(brief["context"], json!(["Verify the checklist"]));
            let released = change(
                &db,
                "status.set",
                json!({"id":id,"revision":blocked["revision"],"status":"todo","resolved":true}),
            )
            .await;
            assert!(released["record"].get("block").is_none());
        }
    }
    for id in [JOB, "job-abcdef-2"] {
        let job = call(&db, "job.get", json!({"id":id})).await;
        let doing = change(
            &db,
            "status.set",
            json!({"id":id,"revision":job["revision"],"status":"doing"}),
        )
        .await;
        change(
            &db,
            "status.set",
            json!({"id":id,"revision":doing["revision"],"status":"completed","result":"Verified"}),
        )
        .await;
    }
    let brief = call(&db, "ticket.brief", json!({"id":TICKET})).await;
    assert_eq!(brief["ticket"]["record"]["status"], "completed");
    assert!(brief["ticket"]["record"].get("handoff").is_none());
    assert_eq!(brief["context"], json!([]));
}
