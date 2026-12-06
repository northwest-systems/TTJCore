use serde_json::{Value, json};
use ttjcore::{PROTOCOL_VERSION, document::Document, store::Store};

const PROJECT: &str = "pj-ABC123-1";
const TASK: &str = "tsk-ABC123-1";
const TICKET: &str = "tkt-ABC123-1";
const JOB: &str = "job-ABC123-1";
const RUN: &str = "run-ABC123-1";
const WORKER: &str = "wkr-ABC123001";

#[test]
fn bundled_json_examples_match_the_document_schema() {
    for (name, source) in [
        (
            "json-format",
            include_str!("../docs/ttj-2.0.0/json-format.md"),
        ),
        (
            "usecases/basic",
            include_str!("../docs/ttj-2.0.0/usecases/basic.md"),
        ),
        (
            "usecases/parallel",
            include_str!("../docs/ttj-2.0.0/usecases/parallel.md"),
        ),
        (
            "usecases/dependencies",
            include_str!("../docs/ttj-2.0.0/usecases/dependencies.md"),
        ),
        (
            "usecases/waiting",
            include_str!("../docs/ttj-2.0.0/usecases/waiting.md"),
        ),
        (
            "usecases/retry",
            include_str!("../docs/ttj-2.0.0/usecases/retry.md"),
        ),
        (
            "usecases/continuation",
            include_str!("../docs/ttj-2.0.0/usecases/continuation.md"),
        ),
        (
            "usecases/handoff",
            include_str!("../docs/ttj-2.0.0/usecases/handoff.md"),
        ),
        (
            "usecases/cancellation",
            include_str!("../docs/ttj-2.0.0/usecases/cancellation.md"),
        ),
        (
            "usecases/review",
            include_str!("../docs/ttj-2.0.0/usecases/review.md"),
        ),
        (
            "usecases/cleanup",
            include_str!("../docs/ttj-2.0.0/usecases/cleanup.md"),
        ),
    ] {
        let source = source.replace("\r\n", "\n");
        for (index, block) in source.split("```json\n").skip(1).enumerate() {
            let json = block.split("\n```").next().unwrap();
            let value: Value = serde_json::from_str(json).unwrap();
            Document::parse(&value)
                .unwrap_or_else(|error| panic!("{name} example {}: {error:?}", index + 1));
        }
    }
}

async fn change(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["actor"] = json!([WORKER]);
    if method != "status.set" {
        p["reason"] = json!("Verified operation");
    }
    db.call(method, p).await.map(|v| v["value"].clone())
}
async fn get(db: &Store, kind: &str, id: &str) -> Value {
    db.call(&format!("{kind}.get"), json!({"id":id}))
        .await
        .unwrap()
}
async fn seed(db: &Store) {
    for (method, p) in [
        (
            "worker.create",
            json!({"record":{"id":WORKER,"name":"Alpha"}}),
        ),
        (
            "project.create",
            json!({"record":{"id":PROJECT,"name":"Example"}}),
        ),
        (
            "task.create",
            json!({"parent":PROJECT,"record":{"id":TASK,"title":"Deliver","criteria":["Verified"]}}),
        ),
        ("ticket.create", ticket(TICKET, JOB)),
    ] {
        change(db, method, p).await.unwrap();
    }
}
fn ticket(id: &str, job: &str) -> Value {
    json!({"record":{"id":id,"task":TASK,"worker":WORKER,"title":"Deliver ticket","exclusions":["Publishing"],"jobs":[{"id":job,"title":"Prepare","criteria":["Checked"],"instructions":"Verify output"}]}})
}
async fn start(db: &Store, job: &str, run: &str) -> ttjcore::Result<Value> {
    let row = get(db, "job", job).await;
    change(
        db,
        "run.start",
        json!({"id":run,"job":job,"revision":row["revision"]}),
    )
    .await
}
async fn wait(db: &Store, run: &str, value: Value) -> ttjcore::Result<Value> {
    let row = get(db, "run", run).await;
    change(
        db,
        "run.wait",
        json!({"id":run,"revision":row["revision"],"wait":value}),
    )
    .await
}
async fn state(
    db: &Store,
    kind: &str,
    id: &str,
    status: &str,
    mut extra: Value,
) -> ttjcore::Result<Value> {
    let row = get(db, kind, id).await;
    extra["id"] = json!(id);
    extra["revision"] = row["revision"].clone();
    extra["status"] = json!(status);
    if status == "blocked" && extra.get("block").is_none() {
        extra["block"] = json!("defect");
    }
    change(db, "status.set", extra).await
}

#[tokio::test]
async fn files_and_store_round_trip_formal_records_after_handoff_loss_and_restart() {
    let directory = std::env::temp_dir().join(format!("ttj-document-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let database = directory.join("test.sqlite");
    let url = format!(
        "sqlite://{}?mode=rwc",
        database.to_string_lossy().replace('\\', "/")
    );
    let db = connect(&url, true).await.unwrap();
    seed(&db).await;
    start(&db, JOB, RUN).await.unwrap();
    wait(&db,RUN,json!({"target":"external review","condition":"Approved","since":"2026-01-01T00:00:00Z","timeout":"2026-01-02T00:00:00Z"})).await.unwrap();
    let job = get(&db, "job", JOB).await;
    change(
        &db,
        "job.update",
        json!({"id":JOB,"revision":job["revision"],"patch":{"resume":"Verify review"}}),
    )
    .await
    .unwrap();
    let ticket = get(&db, "ticket", "tkt-ABC123-1").await;
    let handoff = change(
        &db,
        "handoff.set",
        json!({"id":"tkt-ABC123-1","revision":ticket["revision"],"content":"Draft"}),
    )
    .await
    .unwrap();
    change(
        &db,
        "handoff.clear",
        json!({"id":"tkt-ABC123-1","revision":handoff["revision"]}),
    )
    .await
    .unwrap();
    db.db.close().await.unwrap();
    let db = connect(&url, false).await.unwrap();
    let value = db
        .call("document.export", json!({"project":PROJECT}))
        .await
        .unwrap();
    let document = Document::parse(&value).unwrap();
    assert_eq!(value["protocol"], "TTJ/2.0.0");
    assert!(value["tickets"][0].get("handoff").is_none());
    assert_eq!(value["tickets"][0]["jobs"][0]["resume"], "Verify review");
    assert_eq!(value["tickets"][0]["exclusions"], json!(["Publishing"]));
    let combined = directory.join("combined.json");
    document.write(&combined).unwrap();
    assert_eq!(Document::read(&combined).unwrap(), document);
    let paths = document.write_split(directory.join("split")).unwrap();
    let files: Vec<_> = paths
        .iter()
        .map(|path| Document::read(path).unwrap())
        .collect();
    assert_eq!(Document::merge(files.clone()).unwrap(), document);
    let other = connect("sqlite::memory:", true).await.unwrap();
    for file in files {
        change(
            &other,
            "document.import",
            json!({"documents":[file.to_value()]}),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        other
            .call("document.export", json!({"project":PROJECT}))
            .await
            .unwrap(),
        value
    );
    let run = get(&other, "run", RUN).await;
    change(
        &other,
        "run.finish",
        json!({"id":RUN,"revision":run["revision"],"result":"interrupted"}),
    )
    .await
    .unwrap();
    assert!(
        wait(&other, RUN, json!({"resolved":"2026-01-01T01:00:00Z"}))
            .await
            .is_err()
    );
    db.db.close().await.unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn handoffs_are_volatile_and_job_result_is_independent() {
    let db = connect("sqlite::memory:", true).await.unwrap();
    seed(&db).await;
    start(&db, JOB, RUN).await.unwrap();
    let run = get(&db, "run", RUN).await;
    change(
        &db,
        "run.finish",
        json!({"id":RUN,"revision":run["revision"],"result":"succeeded"}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, "job", JOB).await["record"]["status"], "doing");
    let job = get(&db, "job", JOB).await;
    change(
        &db,
        "job.update",
        json!({"id":JOB,"revision":job["revision"],"patch":{"result":"failed"}}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, "job", JOB).await["record"]["status"], "doing");
    assert!(
        state(
            &db,
            "task",
            TASK,
            "completed",
            json!({"criteria_met":true,"result":"Verified"})
        )
        .await
        .is_err()
    );
    let ticket = get(&db, "ticket", "tkt-ABC123-1").await;
    change(
        &db,
        "handoff.set",
        json!({"id":"tkt-ABC123-1","revision":ticket["revision"],"content":"Review notes"}),
    )
    .await
    .unwrap();
    let brief = db.call("ticket.brief", json!({"id":JOB})).await.unwrap();
    assert_eq!(
        brief["ticket"]["record"]["handoff"]["content"],
        "Review notes"
    );
    assert_eq!(brief["context"], json!(["Review notes"]));
    state(
        &db,
        "job",
        JOB,
        "completed",
        json!({"criteria_met":true,"result":"changes_requested"}),
    )
    .await
    .unwrap();
    let job = get(&db, "job", JOB).await;
    assert_eq!(job["record"]["status"], "completed");
    assert_eq!(job["record"]["result"], "changes_requested");
    let ticket = get(&db, "ticket", "tkt-ABC123-1").await;
    assert!(ticket["record"].get("handoff").is_none());
    state(
        &db,
        "task",
        TASK,
        "completed",
        json!({"criteria_met":true,"result":"Owner verified scope"}),
    )
    .await
    .unwrap();
    let task = get(&db, "task", TASK).await;
    assert!(task["record"].get("handoff").is_none());
    assert!(task["record"].get("handoffs").is_none());
    assert!(task["record"].get("result").is_none());
    assert!(task["record"].get("project").is_none());
    assert!(task["record"].get("tickets").is_none());
    assert!(
        change(
            &db,
            "handoff.set",
            json!({"id":"tkt-ABC123-1","revision":ticket["revision"],"run":RUN,"content":"Late"})
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn mixed_wait_dependencies_remain_acyclic_when_paused_or_blocked() {
    let db = connect("sqlite::memory:", true).await.unwrap();
    seed(&db).await;
    change(&db, "ticket.create", ticket("tkt-ABC123-2", "job-ABC123-2"))
        .await
        .unwrap();
    start(&db, JOB, RUN).await.unwrap();
    start(&db, "job-ABC123-2", "run-ABC123-2").await.unwrap();
    wait(&db, RUN, json!({"target":"tkt-ABC123-2"}))
        .await
        .unwrap();
    state(&db, "job", JOB, "blocked", json!({})).await.unwrap();
    state(&db, "ticket", TICKET, "paused", json!({}))
        .await
        .unwrap();
    assert!(
        wait(&db, "run-ABC123-2", json!({"target":TICKET}))
            .await
            .is_err()
    );
    assert!(
        get(&db, "run", "run-ABC123-2").await["record"]
            .get("wait")
            .is_none()
    );
    assert!(
        wait(&db, RUN, json!({"resolved":"2026-01-01T01:00:00Z"}))
            .await
            .is_err()
    );
    wait(&db, RUN, json!({"target":"tkt-ABC123-2"}))
        .await
        .unwrap();
    assert!(
        wait(&db, "run-ABC123-2", json!({"target":TICKET}))
            .await
            .is_err()
    );
    let run = get(&db, "run", "run-ABC123-2").await;
    change(
        &db,
        "run.finish",
        json!({"id":"run-ABC123-2","revision":run["revision"],"result":"succeeded"}),
    )
    .await
    .unwrap();
    state(
        &db,
        "job",
        "job-ABC123-2",
        "completed",
        json!({"criteria_met":true,"result":"Verified"}),
    )
    .await
    .unwrap();
    wait(&db, RUN, json!({"resolved":"2026-01-01T01:00:00Z"}))
        .await
        .unwrap();
    let run = get(&db, "run", RUN).await;
    change(
        &db,
        "run.finish",
        json!({"id":RUN,"revision":run["revision"],"result":"interrupted"}),
    )
    .await
    .unwrap();
    change(&db, "ticket.create", ticket("tkt-ABC123-3", "job-ABC123-3"))
        .await
        .unwrap();
    start(&db, "job-ABC123-3", "run-ABC123-3").await.unwrap();
    wait(&db, "run-ABC123-3", json!({"target":TICKET}))
        .await
        .unwrap();
    let document = db
        .call("document.export", json!({"project":PROJECT}))
        .await
        .unwrap();
    Document::parse(&document).unwrap();
}

#[tokio::test]
async fn cancellation_closes_runs_preserves_reason_and_new_ticket_references_old() {
    let db = connect("sqlite::memory:", true).await.unwrap();
    seed(&db).await;
    start(&db, JOB, RUN).await.unwrap();
    assert!(
        state(&db, "ticket", TICKET, "canceled", json!({}))
            .await
            .is_err()
    );
    state(
        &db,
        "ticket",
        TICKET,
        "canceled",
        json!({"reason":"Work scope canceled"}),
    )
    .await
    .unwrap();
    let old = get(&db, "ticket", TICKET).await;
    assert_eq!(old["record"]["reason"], "Work scope canceled");
    assert_eq!(old["record"]["worker"], WORKER);
    assert_eq!(old["record"]["jobs"][0]["runs"][0]["result"], "canceled");
    assert_eq!(old["record"]["jobs"][0]["runs"][0]["id"], RUN);
    assert_eq!(get(&db, "run", RUN).await["active"], false);
    assert!(get(&db, "run", RUN).await["record"].get("ended").is_none());

    let mut next = ticket("tkt-ABC123-2", "job-ABC123-2");
    next["record"]["refs"] = json!([{"ticket":TICKET,"kind":"rerun_of","note":"Prior execution stopped and environment verified"}]);
    change(&db, "ticket.create", next).await.unwrap();
    let job = get(&db, "job", "job-ABC123-2").await;
    db.call("run.start",json!({"actor":[WORKER],"reason":"Verified prior stop","job":job["record"]["id"],"revision":job["revision"]})).await.unwrap();
    state(
        &db,
        "task",
        TASK,
        "canceled",
        json!({"reason":"Verified operation"}),
    )
    .await
    .unwrap();
    let next = get(&db, "ticket", "tkt-ABC123-2").await;
    assert_eq!(next["record"]["status"], "canceled");
    assert_eq!(next["record"]["reason"], "Verified operation");
    Document::parse(
        &db.call("document.export", json!({"project":PROJECT}))
            .await
            .unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn import_is_atomic_and_forbidden_fields_do_not_enter_storage() {
    let db = connect("sqlite::memory:", true).await.unwrap();
    seed(&db).await;
    let invalid = json!({"protocol":PROTOCOL_VERSION,"workers":[{"id":"wkr-ABC123002","name":"New"}],"project":{"id":PROJECT,"name":"Conflict"}});
    assert!(
        change(&db, "document.import", json!({"documents":[invalid]}))
            .await
            .is_err()
    );
    assert!(
        db.call("worker.get", json!({"id":"wkr-ABC123002"}))
            .await
            .is_err()
    );
    for key in [
        "claims",
        "generation",
        "run_seq",
        "takeover",
        "activity",
        "observed",
        "assignee",
    ] {
        let mut p = ticket("tkt-ABC123-2", "job-ABC123-2");
        p["record"][key] = json!([]);
        assert!(change(&db, "ticket.create", p).await.is_err());
    }
    let mut empty = json!({"record":{"task":TASK,"worker":WORKER,"title":"No jobs yet","jobs":[],"status":"todo"}});
    for _ in 0..2 {
        let error = change(&db, "ticket.create", empty.clone())
            .await
            .unwrap_err();
        assert!(error.message.contains("at least one Job"));
        empty["record"].as_object_mut().unwrap().remove("jobs");
    }
    let value = db
        .call("document.export", json!({"project":PROJECT}))
        .await
        .unwrap();
    assert_eq!(value.as_object().unwrap().len(), 4);
    for key in ["projects", "tasks", "jobs", "runs"] {
        assert!(value.get(key).is_none());
    }
    assert_eq!(value["tickets"][0]["task"], TASK);
    assert!(value["tickets"][0]["jobs"][0].is_object());
    assert!(value["tickets"][0]["jobs"][0].get("runs").is_none());
}

#[tokio::test]
async fn generated_ids_are_unique_and_sequences_survive_purge() {
    let db = connect("sqlite::memory:", true).await.unwrap();
    let worker = change(&db, "worker.create", json!({"record":{"name":"First"}}))
        .await
        .unwrap();
    let next_worker = change(&db, "worker.create", json!({"record":{"name":"Second"}}))
        .await
        .unwrap();
    let worker_id = worker["record"]["id"].as_str().unwrap();
    assert_ne!(worker["record"]["id"], next_worker["record"]["id"]);
    assert_eq!(worker_id.matches('-').count(), 1);
    assert!(ttjcore::document::is_id_of("worker", worker_id));
    let project = change(&db, "project.create", json!({"record":{"name":"First"}}))
        .await
        .unwrap();
    let next_project = change(&db, "project.create", json!({"record":{"name":"Second"}}))
        .await
        .unwrap();
    let task = change(&db,"task.create",json!({"parent":project["record"]["id"],"record":{"title":"Deliver","criteria":["Checked"]}})).await.unwrap();
    let next_task = change(
        &db,
        "task.create",
        json!({"parent":project["record"]["id"],"record":{"title":"Next","criteria":["Checked"]}}),
    )
    .await
    .unwrap();
    let jobs: Vec<_> = (0..12)
        .map(|n| json!({"title":format!("Job {n}"),"criteria":["Checked"]}))
        .collect();
    let record = json!({"worker":worker_id,"task":task["record"]["id"],"title":"Work","jobs":jobs});
    let first = change(&db, "ticket.create", json!({"record":record}))
        .await
        .unwrap();
    assert_eq!(first["record"]["worker"], worker_id);
    assert!(
        change(
            &db,
            "ticket.create",
            json!({"record":{
                "task":task["record"]["id"],"worker":"wkr-Missing00","title":"Missing worker"
            }})
        )
        .await
        .is_err()
    );
    let second = change(&db,"ticket.create",json!({"record":{"task":next_task["record"]["id"],"worker":worker["record"]["id"],"title":"Next","jobs":[{"title":"New job","criteria":["Checked"]}]}})).await.unwrap();
    for (first, next) in [
        (&project, &next_project),
        (&task, &next_task),
        (&first, &second),
    ] {
        let a = first["record"]["id"].as_str().unwrap();
        let b = next["record"]["id"].as_str().unwrap();
        assert!(ttjcore::document::is_id(a));
        assert_eq!(ttjcore::document::sequence(a).unwrap().1, 1);
        assert_eq!(ttjcore::document::sequence(b).unwrap().1, 2);
        assert_eq!(
            ttjcore::document::sequence(a).unwrap().0,
            ttjcore::document::sequence(b).unwrap().0
        );
    }
    for (index, job) in first["record"]["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        assert_eq!(
            ttjcore::document::sequence(job["id"].as_str().unwrap())
                .unwrap()
                .1,
            index as u64 + 1
        );
    }
    let job_id = first["record"]["jobs"][0]["id"].as_str().unwrap();
    let actor = json!([worker["record"]["id"]]);
    let job = get(&db, "job", job_id).await;
    let run = db
        .call(
            "run.start",
            json!({"actor":actor,"reason":"Start","job":job_id,"revision":job["revision"]}),
        )
        .await
        .unwrap();
    let run = &run["value"]["run"];
    assert_eq!(
        ttjcore::document::sequence(run["record"]["id"].as_str().unwrap())
            .unwrap()
            .1,
        1
    );
    db.call("run.finish",json!({"actor":actor,"reason":"Attempt failed","id":run["record"]["id"],"revision":run["revision"],"result":"failed"})).await.unwrap();
    let job = get(&db, "job", job_id).await;
    let retry = db
        .call(
            "run.start",
            json!({"actor":actor,"job":job_id,"revision":job["revision"]}),
        )
        .await
        .unwrap();
    assert_eq!(
        ttjcore::document::sequence(retry["value"]["run"]["record"]["id"].as_str().unwrap())
            .unwrap()
            .1,
        2
    );
    let task_id = task["record"]["id"].as_str().unwrap();
    state(
        &db,
        "task",
        task_id,
        "canceled",
        json!({"reason":"Verified operation"}),
    )
    .await
    .unwrap();
    let task = get(&db, "task", task_id).await;
    change(
        &db,
        "task.purge",
        json!({"id":task_id,"revision":task["revision"]}),
    )
    .await
    .unwrap();
    let third = change(
        &db,
        "task.create",
        json!({"parent":project["record"]["id"],"record":{"title":"Third","criteria":["Checked"]}}),
    )
    .await
    .unwrap();
    assert_eq!(
        ttjcore::document::sequence(third["record"]["id"].as_str().unwrap())
            .unwrap()
            .1,
        3
    );
    assert!(change(&db,"task.create",json!({"parent":project["record"]["id"],"record":{"id":task_id,"title":"Reuse","criteria":["Rejected"]}})).await.is_err());
}

#[tokio::test]
async fn concurrent_reverse_waits_cannot_both_commit_and_static_edges_also_count() {
    let path = std::env::temp_dir().join(format!("ttj-graph-{}.sqlite", uuid::Uuid::new_v4()));
    let url = format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    );
    let db = connect(&url, true).await.unwrap();
    let other = connect(&url, false).await.unwrap();
    seed(&db).await;
    change(&db, "ticket.create", ticket("tkt-ABC123-2", "job-ABC123-2"))
        .await
        .unwrap();
    start(&db, JOB, RUN).await.unwrap();
    start(&db, "job-ABC123-2", "run-ABC123-2").await.unwrap();
    let (left, right) = tokio::join!(
        wait(&db, RUN, json!({"target":"tkt-ABC123-2"})),
        wait(&other, "run-ABC123-2", json!({"target":TICKET})),
    );
    assert_ne!(left.is_ok(), right.is_ok());
    db.db.close().await.unwrap();
    other.db.close().await.unwrap();
    std::fs::remove_file(path).unwrap();
    let db = connect("sqlite::memory:", true).await.unwrap();
    seed(&db).await;
    let mut second = ticket("tkt-ABC123-2", "job-ABC123-2");
    second["record"]["depends"] = json!([TICKET]);
    change(&db, "ticket.create", second).await.unwrap();
    start(&db, JOB, RUN).await.unwrap();
    assert!(
        wait(&db, RUN, json!({"target":"tkt-ABC123-2"}))
            .await
            .is_err()
    );
    let mut value = db
        .call("document.export", json!({"project":PROJECT}))
        .await
        .unwrap();
    value["tickets"][0]["jobs"][0]["runs"][0]["wait"] = json!({"target":"tkt-ABC123-2"});
    assert!(Document::parse(&value).is_err());
}

async fn connect(url: &str, initialize: bool) -> ttjcore::Result<Store> {
    Store::connect(url, initialize).await
}
