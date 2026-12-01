use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
use serde_json::{Value, json};
use ttjcore::{document::Document, entity::record, store::Store};

const P: &str = "pj-common-1";
const T: &str = "tsk-common-1";
const A: &str = "tkt-common-1";
const B: &str = "tkt-common-2";
const J: &str = "job-common-1";
const K: &str = "job-common-2";
const R: &str = "run-common-1";
const W: &str = "wkr-common-1";

async fn database() -> Store {
    Store::connect("sqlite::memory:", true).await.unwrap()
}
async fn get(db: &Store, kind: &str, id: &str) -> Value {
    db.call(&format!("{kind}.get"), json!({"id":id}))
        .await
        .unwrap()
}
async fn call(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["reason"] = json!("Verified work operation");
    db.call(method, p).await.map(|v| v["value"].clone())
}
async fn admin(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["actor"] = json!([W]);
    call(db, method, p).await
}
async fn execution(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["actor"] = json!([W]);
    call(db, method, p).await
}
async fn state(
    db: &Store,
    kind: &str,
    id: &str,
    status: &str,
    mut p: Value,
) -> ttjcore::Result<Value> {
    p["id"] = json!(id);
    p["revision"] = get(db, kind, id).await["revision"].clone();
    p["status"] = json!(status);
    admin(db, "status.set", p).await
}
fn ticket(id: &str, jobs: &[&str]) -> Value {
    json!({"record":{"id":id,"task_id":T,"worker_id":W,"title":"Work","jobs":jobs.iter().map(|id| json!({"id":id,"title":"Check","criteria":["Verified"],"run":true})).collect::<Vec<_>>()}})
}
async fn seed(db: &Store, jobs: &[&str]) {
    for (method, p) in [
        (
            "worker.create",
            json!({"record":{"id":W,"name":"Reviewer"}}),
        ),
        ("project.create", json!({"record":{"id":P,"name":"Work"}})),
        (
            "task.create",
            json!({"parent":P,"record":{"id":T,"title":"Deliver","criteria":["Verified"]}}),
        ),
        ("ticket.create", ticket(A, jobs)),
    ] {
        admin(db, method, p).await.unwrap();
    }
}
async fn start(db: &Store, job: &str, id: &str) -> ttjcore::Result<Value> {
    execution(db,"run.start",json!({"job":job,"revision":get(db,"job",job).await["revision"],"id":id,"safety":"Previous process stopped and effects verified"})).await
}
async fn finish(db: &Store, id: &str) {
    execution(
        db,
        "run.finish",
        json!({"id":id,"revision":get(db,"run",id).await["revision"],"result":"succeeded"}),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn prepared_runs_and_one_append_operation_preserve_existing_order() {
    let db = database().await;
    seed(&db, &[J]).await;
    let first = start(&db, J, R).await.unwrap();
    let ticket = get(&db, "ticket", A).await;
    let request = json!({
        "actor":[W],
        "operation":"append-plan",
        "parent":A,
        "revision":ticket["revision"],
        "jobs":[
            {"id":K,"title":"Check final evidence","criteria":["Evidence verified"],"display":{"icon":"test"}},
            {"id":"job-common-3","title":"Save evidence","criteria":["Evidence saved"],"run":true}
        ]
    });
    for jobs in [
        json!([]),
        json!([request["jobs"][0].clone(), {"title":"Invalid","criteria":[]}]),
    ] {
        let mut invalid = request.clone();
        invalid["jobs"] = jobs;
        assert!(db.call("job.create", invalid).await.is_err());
        assert_eq!(get(&db, "ticket", A).await, ticket);
    }
    let appended = db.call("job.create", request.clone()).await.unwrap();
    let result = &appended["value"];
    assert_eq!(result.as_array().unwrap().len(), 2);
    assert_eq!(result[0]["record"]["status"], "todo");
    assert_eq!(result[0]["display"]["icon"], "test");
    assert_eq!(result[1]["record"]["status"], "todo");
    assert_eq!(result[1]["record"]["run"], true);
    assert_eq!(appended, db.call("job.create", request).await.unwrap());
    let ticket = get(&db, "ticket", A).await;
    assert_eq!(ticket["record"]["appended"], true);
    assert_eq!(ticket["record"]["jobs"][0]["id"], J);
    assert_eq!(ticket["record"]["jobs"][1]["id"], K);
    assert_eq!(ticket["record"]["jobs"][2]["id"], "job-common-3");
    assert_eq!(
        ticket["record"]["jobs"][0]["runs"][0]["id"],
        first["run"]["record"]["id"]
    );
    assert!(
        admin(
            &db,
            "job.create",
            json!({"parent":A,"revision":ticket["revision"],"jobs":[{
                "title":"Another Job","criteria":["Verified"]
            }]})
        )
        .await
        .is_err()
    );

    finish(&db, R).await;
    state(
        &db,
        "job",
        J,
        "completed",
        json!({"criteria_met":true,"result":"Evidence recorded"}),
    )
    .await
    .unwrap();
    let rejected = start(&db, K, "run-common-2").await.unwrap_err();
    assert!(rejected.message.contains("without Run"));
    db.call(
        "status.set",
        json!({"actor":[W],"mode":"execution","id":K,"revision":get(&db,"job",K).await["revision"],"status":"doing"}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, "job", K).await["record"]["status"], "doing");
    assert_eq!(
        db.call("document.export", json!({"project":P}))
            .await
            .unwrap()["tickets"][0]["appended"],
        true
    );
}

#[tokio::test]
async fn started_task_title_and_criteria_can_change_without_a_reason() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    let task = db
        .call(
            "task.update",
            json!({"actor":["owner"],"id":T,"revision":get(&db,"task",T).await["revision"],"patch":{"title":"Deliver the verified result"}}),
        )
        .await
        .unwrap();
    assert_eq!(
        task["value"]["record"]["title"],
        "Deliver the verified result"
    );
    let criteria = json!(["Verified against the revised requirements"]);
    let updated = db
        .call(
            "task.update",
            json!({"actor":["owner"],"id":T,"revision":task["value"]["revision"],"patch":{"criteria":criteria}}),
        )
        .await
        .unwrap();
    assert_eq!(updated["value"]["record"]["criteria"], criteria);
}

#[tokio::test]
async fn later_job_starts_after_a_successful_run_without_extra_safety_text() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    start(&db, J, R).await.unwrap();
    finish(&db, R).await;
    state(
        &db,
        "job",
        J,
        "completed",
        json!({"criteria_met":true,"result":"Evidence recorded"}),
    )
    .await
    .unwrap();
    db.call(
        "run.start",
        json!({"actor":[W],"job":K,"revision":get(&db,"job",K).await["revision"]}),
    )
    .await
    .unwrap();
}

async fn wait(db: &Store, target: &str) {
    execution(db,"run.wait",json!({"id":R,"revision":get(db,"run",R).await["revision"],"wait":{"target":target,"condition":"Verified response","since":"2026-01-01T00:00:00Z","resume_point":"Check response"}})).await.unwrap();
}
async fn evidence(db: &Store, status: &str) -> Value {
    json!({"id":J,"revision":get(db,"job",J).await["revision"],"evidence_run":R,"run_revision":get(db,"run",R).await["revision"],"evidence":"Matched signed approval to the pending request","wait_met":true,"criteria_met":true,"result":"approved","status":status})
}

async fn snapshot(db: &Store) -> Value {
    db.call("project.snapshot", json!({"id":P})).await.unwrap()
}

#[tokio::test]
async fn worker_continues_existing_work_after_reconnecting() {
    let directory = std::env::temp_dir().join(format!("ttj-continue-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        directory.join("test.sqlite").display()
    );
    let db = Store::connect(&url, true).await.unwrap();
    seed(&db, &[J, K]).await;
    for (id, status) in [(J, "doing"), (J, "completed"), (K, "doing")] {
        execution(
            &db,
            "status.set",
            json!({"id":id,"revision":get(&db,"job",id).await["revision"],
            "status":status,"criteria_met":true,"result":"Saved work"}),
        )
        .await
        .unwrap();
    }
    admin(
        &db,
        "job.update",
        json!({"id":K,"revision":get(&db,"job",K).await["revision"],
        "patch":{"result":"Continued from the saved position"}}),
    )
    .await
    .unwrap();
    let before = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    db.db.clone().close().await.unwrap();
    drop(db);
    let reconnected = Store::connect(&url, false).await.unwrap();
    assert_eq!(
        reconnected
            .call("ticket.snapshot", json!({"id":A}))
            .await
            .unwrap(),
        before
    );
    execution(
        &reconnected,
        "status.set",
        json!({"id":K,
        "revision":get(&reconnected,"job",K).await["revision"],"status":"completed"}),
    )
    .await
    .unwrap();
    let ticket = get(&reconnected, "ticket", A).await;
    assert_eq!(ticket["record"]["status"], "completed");
    assert_eq!(
        ticket["record"]["jobs"][1]["result"],
        "Continued from the saved position"
    );
    assert_eq!(ticket["record"]["jobs"].as_array().unwrap().len(), 2);
    assert_eq!(ticket["record"]["jobs"][0]["id"], J);
    assert_eq!(ticket["record"]["jobs"][0]["result"], "Saved work");
    assert_eq!(ticket["record"]["jobs"][1]["id"], K);
    assert!(ticket["record"].get("session_id").is_none());
    assert!(
        get(&reconnected, "job", J).await["record"]
            .get("runs")
            .is_none()
    );
    reconnected.db.clone().close().await.unwrap();
    drop(reconnected);
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn review_uses_standard_jobs_and_has_no_special_contract() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    for (id, status, result) in [
        (J, "doing", "Requested review"),
        (J, "waiting", "Awaiting result"),
        (J, "completed", "changes_requested"),
        (K, "doing", "Checking planned corrections"),
        (K, "completed", "passed"),
    ] {
        execution(
            &db,
            "status.set",
            json!({"id":id,"revision":get(&db,"job",id).await["revision"],
            "status":status,"resolved":true,"criteria_met":true,"result":result}),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        get(&db, "job", J).await["record"]["result"],
        "changes_requested"
    );
    assert_eq!(get(&db, "ticket", A).await["record"]["status"], "completed");
    let methods = db.call("rpc.discover", json!({})).await.unwrap();
    assert!(!methods.to_string().contains("ticket.review_"));
    assert!(!methods.to_string().contains("session."));
    assert!(methods["record_fields"].get("session").is_none());
    for method in [
        "ticket.review_request",
        "ticket.review_result",
        "ticket.review_handoff",
        "session.create",
    ] {
        assert_eq!(
            execution(&db, method, json!({})).await.unwrap_err().code,
            -32601
        );
    }
    let exported = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    assert!(exported.get("sessions").is_none());
    assert!(exported["tickets"][0].get("review").is_none());
    assert!(exported["tickets"][0].get("rereview_of").is_none());
    for field in ["session_id", "review", "rereview_of"] {
        let mut record = ticket(B, &["job-common-3"]);
        record["record"][field] = json!("Unsupported field");
        assert!(admin(&db, "ticket.create", record).await.is_err());
    }
}

#[tokio::test]
async fn work_reads_only_include_active_knowledge_linked_to_the_ticket() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    for id in ["shared", "task-only", "first", "second", "unlinked"] {
        admin(
            &db,
            "knowledge.create",
            json!({"parent":P,"record":{
                "id":id,"content":format!("Work rule for {id}")
            }}),
        )
        .await
        .unwrap();
    }
    for (kind, id, references) in [
        ("task", T, json!(["shared", "task-only"])),
        ("ticket", A, json!(["shared", "first"])),
        ("ticket", B, json!(["second"])),
    ] {
        admin(
            &db,
            &format!("{kind}.update"),
            json!({"id":id,
            "revision":get(&db,kind,id).await["revision"],"patch":{"knowledges":references}}),
        )
        .await
        .unwrap();
    }
    admin(&db,"knowledge.create",json!({"parent":P,"record":{
        "id":"first-revised","content":"Revised work rule. Reason: new evidence.","supersedes":"first"
    }})).await.unwrap();
    let superseded = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(superseded["context"], json!(["Work rule for shared"]));
    // Adopting a new generation is an explicit Ticket reference update.
    admin(
        &db,
        "ticket.update",
        json!({"id":A,"revision":get(&db,"ticket",A).await["revision"],
        "patch":{"knowledges":["shared","first-revised"]}}),
    )
    .await
    .unwrap();

    let ids = |items: &Value| {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["record"]["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let task_only = db.call("knowledge.list", json!({"task":T})).await.unwrap();
    assert_eq!(ids(&task_only["items"]), ["shared", "task-only"]);
    let first = db.call("ticket.snapshot", json!({"id":J})).await.unwrap();
    assert_eq!(
        first["context"],
        json!([
            "Revised work rule. Reason: new evidence.",
            "Work rule for shared"
        ])
    );
    let second = db
        .call("knowledge.list", json!({"ticket":B}))
        .await
        .unwrap();
    assert_eq!(ids(&second["items"]), ["second"]);
    assert_eq!(
        get(&db, "knowledge", "unlinked").await["record"]["id"],
        "unlinked"
    );

    admin(
        &db,
        "ticket.update",
        json!({"id":A,"revision":get(&db,"ticket",A).await["revision"],
        "patch":{"knowledges":["shared","first-revised","unlinked"]}}),
    )
    .await
    .unwrap();
    let first = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(
        first["context"],
        json!([
            "Revised work rule. Reason: new evidence.",
            "Work rule for shared",
            "Work rule for unlinked"
        ])
    );
    let older = get(&db, "knowledge", "first").await;
    assert!(
        admin(
            &db,
            "knowledge.update",
            json!({"id":"first","revision":older["revision"],
        "patch":{"content":"Change old version"}})
        )
        .await
        .is_err()
    );
    admin(
        &db,
        "project.create",
        json!({"record":{"id":"pj-common-2","name":"Other project"}}),
    )
    .await
    .unwrap();
    let foreign = admin(
        &db,
        "knowledge.create",
        json!({"parent":"pj-common-2",
        "record":{"id":"foreign","content":"Different project"}}),
    )
    .await
    .unwrap();
    assert!(
        admin(
            &db,
            "ticket.update",
            json!({"id":A,
        "revision":get(&db,"ticket",A).await["revision"],
        "patch":{"knowledges":[foreign["record"]["id"]]}})
        )
        .await
        .is_err()
    );
    let document = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    let restored = database().await;
    admin(
        &restored,
        "document.import",
        json!({"documents":[document]}),
    )
    .await
    .unwrap();
    let restored_scope = restored
        .call("knowledge.list", json!({"ticket":A}))
        .await
        .unwrap();
    assert_eq!(
        ids(&restored_scope["items"]),
        ["first-revised", "shared", "unlinked"]
    );
}

#[tokio::test]
async fn snapshot_only_returns_context_for_the_requested_ticket_or_job() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    let empty_view = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(empty_view["context"], json!([]));
    let task = get(&db, "task", T).await;
    let ticket_handoff = json!({"current_ticket_id":A,"context":"Ticket-level work"});
    let job_handoff = json!({"current_job_id":J,"context":"First Job"});
    let other_job = json!({"current_ticket_id":A,"current_job_id":K,"context":"Second Job"});
    admin(&db,"task.update",json!({"id":T,"revision":task["revision"],
        "patch":{"handoff":job_handoff,"handoffs":[ticket_handoff,other_job,{"context":"Unassigned"},{"current_ticket_id":A}]}
    })).await.unwrap();
    let ticket_view = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(
        ticket_view["context"],
        json!(["Ticket-level work", "Second Job", "First Job"])
    );
    assert!(ticket_view.get("knowledge").is_none());
    assert!(ticket_view["task"]["record"].get("handoff").is_none());
    assert!(ticket_view["task"]["record"].get("handoffs").is_none());
    let job_view = db.call("ticket.snapshot", json!({"id":K})).await.unwrap();
    assert_eq!(
        job_view["context"],
        json!(["Ticket-level work", "Second Job"])
    );
    let stored = get(&db, "task", T).await;
    assert_eq!(stored["record"]["handoff"], job_handoff);
    assert_eq!(stored["record"]["handoffs"][0], ticket_handoff);
}

#[tokio::test]
async fn ordinary_handoff_reaches_its_target_ticket() {
    let db = database().await;
    seed(&db, &[J]).await;

    let target = ticket(B, &[K]);
    admin(&db, "ticket.create", target).await.unwrap();
    let other = "tkt-common-3";
    admin(&db, "ticket.create", ticket(other, &["job-common-3"]))
        .await
        .unwrap();
    let note = json!({"current_ticket_id":A,"current_job_id":J,"target_ticket_id":B,"received_by_ticket_id":B,
        "context":"Continue checking the recovered files","stop_position":"Before checksum verification",
        "blockers":["Waiting for the checksum list"],"notes":["Compare the two lists"]});
    let task = get(&db, "task", T).await;
    let mut invalid = note.clone();
    invalid["received_by_ticket_id"] = json!(other);
    assert!(
        admin(
            &db,
            "task.update",
            json!({"id":T,"revision":task["revision"],
        "patch":{"handoffs":[invalid]}})
        )
        .await
        .is_err()
    );
    admin(
        &db,
        "task.update",
        json!({"id":T,"revision":task["revision"],
            "patch":{"handoffs":[note,{"context":"Another scope","target_ticket_id":other}]}
        }),
    )
    .await
    .unwrap();
    let target = db.call("ticket.snapshot", json!({"id":K})).await.unwrap();
    assert_eq!(
        target["context"],
        json!([
            "Continue checking the recovered files\n停止位置 Before checksum verification\nブロッカー Waiting for the checksum list\nCompare the two lists"
        ])
    );
    assert_eq!(get(&db, "task", T).await["record"]["handoffs"][0], note);
    let other = db
        .call("ticket.snapshot", json!({"id":other}))
        .await
        .unwrap();
    assert_eq!(other["context"], json!(["Another scope"]));
}

#[tokio::test]
async fn removed_progress_method_is_not_advertised_or_accepted() {
    let db = database().await;
    let methods = db.call("rpc.discover", json!({})).await.unwrap();
    assert!(!methods.to_string().contains("run.progress"));
    assert_eq!(
        execution(&db, "run.progress", json!({}))
            .await
            .unwrap_err()
            .code,
        -32601
    );
}

#[tokio::test]
async fn worker_changes_work_during_and_after_an_optional_run() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    let job = get(&db, "job", J).await;
    let transition =
        json!({"mode":"execution","id":J,"revision":job["revision"],"status":"waiting"});
    let mut foreign = transition.clone();
    foreign["actor"] = json!(["wkr-common-99"]);
    assert!(call(&db, "status.set", foreign).await.is_err());
    execution(&db, "status.set", transition).await.unwrap();
    assert_eq!(get(&db, "ticket", A).await["record"]["status"], "waiting");
    execution(
        &db,
        "status.set",
        json!({"mode":"execution","id":J,
        "revision":get(&db,"job",J).await["revision"],"status":"doing","resolved":true}),
    )
    .await
    .unwrap();
    let completed = json!({"mode":"execution","id":J,"revision":get(&db,"job",J).await["revision"],
        "status":"completed","criteria_met":true,"result":"Verified"});
    assert!(execution(&db, "status.set", completed).await.is_err());
    finish(&db, R).await;
    execution(
        &db,
        "status.set",
        json!({"mode":"execution","id":J,"revision":get(&db,"job",J).await["revision"],
        "status":"completed","criteria_met":true,"result":"Verified"}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, "ticket", A).await["record"]["status"], "completed");
}

#[tokio::test]
async fn knowledge_corrections_keep_history_and_superseded_versions_are_immutable() {
    let db = database().await;
    seed(&db, &[J]).await;
    let first = admin(
        &db,
        "knowledge.create",
        json!({"parent":P,
        "record":{"id":"correction","content":"Typo. Reason: observed result."}}),
    )
    .await
    .unwrap();
    let corrected = admin(
        &db,
        "knowledge.update",
        json!({"id":"correction","revision":first["revision"],
        "patch":{"content":"Corrected. Reason: observed result."}}),
    )
    .await
    .unwrap();
    assert!(corrected["revision"].as_i64() > first["revision"].as_i64());
    let events = db
        .call("timeline.list", json!({"project":P}))
        .await
        .unwrap();
    assert!(
        events
            .to_string()
            .contains("Typo. Reason: observed result.")
    );
    assert!(
        events
            .to_string()
            .contains("Corrected. Reason: observed result.")
    );
    admin(
        &db,
        "knowledge.create",
        json!({"parent":P,"record":{"id":"generation",
        "content":"New rule. Reason: new evidence.","supersedes":"correction"}}),
    )
    .await
    .unwrap();
    let old = get(&db, "knowledge", "correction").await;
    for params in [
        json!({"patch":{"content":"Overwrite"}}),
        json!({"patch":{"status":"active"}}),
        json!({"patch":{},"display":{"summary":"Overwrite"}}),
    ] {
        let mut params = params;
        params["id"] = json!("correction");
        params["revision"] = old["revision"].clone();
        assert!(admin(&db, "knowledge.update", params).await.is_err());
        assert_eq!(get(&db, "knowledge", "correction").await, old);
    }
    assert!(
        admin(
            &db,
            "knowledge.create",
            json!({"parent":P,
        "record":{"content":"Invalid scope owner","applies_to":[A]}})
        )
        .await
        .is_err()
    );
    assert!(
        admin(
            &db,
            "knowledge.create",
            json!({"parent":P,
        "record":{"content":"Invalid separate reason","basis":"Reason"}})
        )
        .await
        .is_err()
    );
}
#[tokio::test]
async fn one_shot_creates_one_job_atomically_and_replays_the_result() {
    let db = database().await;
    seed(&db, &[J]).await;
    let before = snapshot(&db).await;
    let mut params = json!({
        "parent":P, "worker_id":"wkr-missing-1", "operation":"one-shot-test",
        "record":{"title":"Check release","criteria":["Release responds"],"deadline":"2026-12-02T12:00:00Z"}
    });
    assert!(
        admin(&db, "task.create_one_shot", params.clone())
            .await
            .is_err()
    );
    assert_eq!(snapshot(&db).await, before);
    let mut with_worker = params.clone();
    with_worker.as_object_mut().unwrap().remove("worker_id");
    with_worker["worker_name"] = json!("New Worker");
    with_worker["record"]["criteria"] = json!([]);
    assert!(
        admin(&db, "task.create_one_shot", with_worker)
            .await
            .is_err()
    );
    assert_eq!(snapshot(&db).await, before);

    params["worker_id"] = json!(W);
    let created = admin(&db, "task.create_one_shot", params.clone())
        .await
        .unwrap();
    assert_eq!(
        admin(&db, "task.create_one_shot", params).await.unwrap(),
        created
    );
    let task = &created["task"]["record"];
    let ticket = &created["ticket"]["record"];
    let jobs = ticket["jobs"].as_array().unwrap();
    assert_eq!(ticket["task_id"], task["id"]);
    assert_eq!(ticket["worker_id"], W);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["title"], task["title"]);
    assert_eq!(jobs[0]["criteria"], task["criteria"]);
    assert_eq!(jobs[0]["status"], "todo");
}

#[tokio::test]
async fn worker_updates_its_handoffs_without_overwriting_another_ticket() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    let inbound = json!({"current_ticket_id":B,"target_ticket_id":A,"context":"Incoming"});
    admin(
        &db,
        "task.update",
        json!({"id":T,"revision":get(&db,"task",T).await["revision"],
        "patch":{"handoffs":[inbound]}}),
    )
    .await
    .unwrap();
    let mut update = json!({"id":T,"revision":get(&db,"task",T).await["revision"],"ticket_id":A,
        "patch":{"handoffs":[{"current_job_id":J,"context":"Continue here"}]}});
    let mut foreign = update.clone();
    foreign["actor"] = json!(["wkr-common-99"]);
    assert!(call(&db, "task.update", foreign).await.is_err());
    let mut forged = update.clone();
    forged["patch"]["handoffs"][0]["current_ticket_id"] = json!(B);
    assert!(execution(&db, "task.update", forged).await.is_err());
    execution(&db, "task.update", update.clone()).await.unwrap();
    let stored = get(&db, "task", T).await;
    assert_eq!(stored["record"]["handoffs"][0], inbound);
    assert_eq!(stored["record"]["handoffs"][1]["worker_id"], W);
    assert_eq!(stored["record"]["handoffs"][1]["context"], "Continue here");
    update["revision"] = stored["revision"].clone();
    update["patch"]["handoffs"] = json!([]);
    update["removed_handoffs"] = json!([inbound]);
    execution(&db, "task.update", update).await.unwrap();
    assert_eq!(
        get(&db, "task", T).await["record"]["handoffs"],
        json!([
            {"current_ticket_id":B,"context":"Incoming"}
        ])
    );
}

#[tokio::test]
async fn execution_handoff_matches_its_ticket_job_and_worker() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    admin(&db, "ticket.create", ticket(B, &["job-common-3"]))
        .await
        .unwrap();
    start(&db, J, R).await.unwrap();
    start(&db, "job-common-3", "run-common-2").await.unwrap();
    let valid =
        json!({"current_ticket_id":A,"current_job_id":J,"worker_id":W,"context":"Current work"});
    for (field, wrong) in [
        ("current_ticket_id", B),
        ("current_job_id", K),
        ("worker_id", "wkr-common-2"),
    ] {
        for mut handoff in [valid.clone(), json!({})] {
            handoff[field] = json!(wrong);
            let before = snapshot(&db).await;
            assert!(execution(&db,"task.update",json!({"id":T,"revision":get(&db,"task",T).await["revision"],"run":R,"patch":{"handoff":handoff},"display":{"summary":"Must roll back"}})).await.is_err());
            assert_eq!(before, snapshot(&db).await);
        }
    }
    for handoff in [
        valid.clone(),
        json!({"context":"Context only"}),
        Value::Null,
    ] {
        execution(&db,"task.update",json!({"id":T,"revision":get(&db,"task",T).await["revision"],"run":R,"patch":{"handoff":handoff}})).await.unwrap();
    }
    let other = json!({"current_ticket_id":B,"current_job_id":"job-common-3","worker_id":W});
    admin(
        &db,
        "task.update",
        json!({"id":T,"revision":get(&db,"task",T).await["revision"],"patch":{"handoff":other}}),
    )
    .await
    .unwrap();
    execution(&db,"task.update",json!({"id":T,"revision":get(&db,"task",T).await["revision"],"run":R,"patch":{"handoff":valid}})).await.unwrap();
    assert_eq!(
        get(&db, "task", T).await["record"]["handoff"]["current_ticket_id"],
        A
    );
    assert!(
        get(&db, "run", "run-common-2").await["active"]
            .as_bool()
            .unwrap()
    );
}

#[tokio::test]
async fn paused_parent_prevents_advancement_but_allows_reporting_and_explicit_release() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    state(&db, "task", T, "paused", json!({})).await.unwrap();
    for waiting in [false, true] {
        if waiting {
            wait(&db, "external approval").await;
        }
        for kind in ["job", "ticket"] {
            let id = if kind == "job" { J } else { A };
            for management in [false, true] {
                let before = snapshot(&db).await;
                let p = json!({"id":id,"revision":get(&db,kind,id).await["revision"],"status":"doing","release":true,"resolved":true});
                let result = if management {
                    admin(&db, "status.set", p).await
                } else {
                    let mut p = p;
                    p["run"] = json!(R);
                    execution(&db, "status.set", p).await
                };
                assert!(result.is_err());
                assert_eq!(before, snapshot(&db).await);
            }
        }
    }
    finish(&db, R).await;
    let before = snapshot(&db).await;
    assert!(start(&db, J, "run-common-2").await.is_err());
    assert!(
        admin(&db, "job.accept_evidence", evidence(&db, "completed").await)
            .await
            .is_err()
    );
    assert!(state(&db, "task", T, "doing", json!({})).await.is_err());
    assert_eq!(before, snapshot(&db).await);
    state(&db, "task", T, "doing", json!({"release":true}))
        .await
        .unwrap();
    admin(&db, "job.accept_evidence", evidence(&db, "completed").await)
        .await
        .unwrap();
    assert_eq!(get(&db, "ticket", A).await["record"]["status"], "completed");

    let canceled = database().await;
    seed(&canceled, &[J]).await;
    start(&canceled, J, R).await.unwrap();
    state(&canceled, "task", T, "paused", json!({}))
        .await
        .unwrap();
    state(&canceled, "task", T, "canceled", json!({}))
        .await
        .unwrap();
    assert_eq!(get(&canceled, "run", R).await["active"], false);
    canceled
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();

    let unstarted = database().await;
    seed(&unstarted, &[J]).await;
    state(&unstarted, "task", T, "paused", json!({}))
        .await
        .unwrap();
    let before = snapshot(&unstarted).await;
    assert!(
        state(&unstarted, "job", J, "todo", json!({"release":true}))
            .await
            .is_err()
    );
    assert!(start(&unstarted, J, R).await.is_err());
    assert_eq!(before, snapshot(&unstarted).await);
    state(&unstarted, "task", T, "todo", json!({"release":true}))
        .await
        .unwrap();
    start(&unstarted, J, R).await.unwrap();
}

#[tokio::test]
async fn live_ticket_wait_resolution_requires_completion_and_preserves_pending_edges() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    start(&db, J, R).await.unwrap();
    admin(
        &db,
        "ticket.create",
        ticket("tkt-common-3", &["job-common-3"]),
    )
    .await
    .unwrap();
    state(
        &db,
        "ticket",
        "tkt-common-3",
        "canceled",
        json!({"cancel_reason":"Scope canceled"}),
    )
    .await
    .unwrap();
    for target in [B, "tkt-common-3", "tkt-common-99"] {
        let before = snapshot(&db).await;
        assert!(execution(&db,"run.wait",json!({"id":R,"revision":get(&db,"run",R).await["revision"],"wait":{"target":target,"resolved":"2026-01-01T01:00:00Z"}})).await.is_err());
        assert_eq!(before, snapshot(&db).await);
    }
    wait(&db, B).await;
    for patch in [
        json!({"resolved":"2026-01-01T01:00:00Z"}),
        json!({"target":"external","resolved":"2026-01-01T01:00:00Z"}),
        json!({"target":"external"}),
    ] {
        let before = snapshot(&db).await;
        assert!(
            execution(
                &db,
                "run.wait",
                json!({"id":R,"revision":get(&db,"run",R).await["revision"],"wait":patch})
            )
            .await
            .is_err()
        );
        assert_eq!(before, snapshot(&db).await);
    }
    let before = snapshot(&db).await;
    assert!(
        admin(
            &db,
            "ticket.update",
            json!({"id":B,"revision":get(&db,"ticket",B).await["revision"],"patch":{"depends":[A]}})
        )
        .await
        .is_err()
    );
    assert_eq!(before, snapshot(&db).await);
    state(&db, "job", K, "canceled", json!({})).await.unwrap();
    admin(
        &db,
        "ticket.delete",
        json!({"id":B,"revision":get(&db,"ticket",B).await["revision"]}),
    )
    .await
    .unwrap();
    execution(&db,"run.wait",json!({"id":R,"revision":get(&db,"run",R).await["revision"],"wait":{"resolved":"2026-01-01T01:00:00Z"}})).await.unwrap();
    assert_eq!(get(&db, "run", R).await["record"]["wait"]["target"], B);
    assert!(get(&db, "run", R).await["record"]["wait"]["resolved"].is_string());
    state(&db, "job", J, "doing", json!({"resolved":true}))
        .await
        .unwrap();
    finish(&db, R).await;
}

#[tokio::test]
async fn exports_reject_open_stop_requests_until_the_run_is_closed() {
    for scope in ["task", "ticket", "job"] {
        let db = database().await;
        seed(&db, &[J]).await;
        start(&db, J, R).await.unwrap();
        db.call("document.export", json!({"project":P}))
            .await
            .unwrap();
        let id = match scope {
            "task" => T,
            "ticket" => A,
            _ => J,
        };
        state(&db, scope, id, "paused", json!({})).await.unwrap();
        state(&db, scope, id, "doing", json!({"release":true}))
            .await
            .unwrap();
        let before = snapshot(&db).await;
        for p in [json!({"project":P}), json!({"tickets":[A]})] {
            let error = db.call("document.export", p).await.unwrap_err();
            assert!(
                error
                    .message
                    .contains("without losing its execution or resume guards")
            );
            assert_eq!(before, snapshot(&db).await);
        }
        finish(&db, R).await;
        let value = db
            .call("document.export", json!({"project":P}))
            .await
            .unwrap();
        let document = Document::parse(&value).unwrap();
        let directory =
            std::env::temp_dir().join(format!("ttj-stop-export-{}", uuid::Uuid::new_v4()));
        let paths = document.write_split(&directory).unwrap();
        assert_eq!(
            Document::merge(
                paths
                    .iter()
                    .map(Document::read)
                    .collect::<ttjcore::Result<Vec<_>>>()
                    .unwrap()
            )
            .unwrap(),
            document
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[tokio::test]
async fn task_operations_need_no_role_and_work_updates_check_current_execution() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    for (method, kind, id, patch) in [
        ("job.update", "job", J, json!({"resume":"Continue here"})),
        (
            "task.update",
            "task",
            T,
            json!({"handoff":{"context":"Current context"}}),
        ),
        ("status.set", "job", J, json!({})),
    ] {
        let mut p = json!({"id":id,"revision":get(&db,kind,id).await["revision"],"patch":patch,"status":"waiting"});
        p["run"] = json!(R);
        p["actor"] = json!(["wkr-common-99"]);
        assert!(call(&db, method, p.clone()).await.is_err());
        p["actor"] = json!(["stranger"]);
        assert!(call(&db, method, p.clone()).await.is_err());
        execution(&db, method, p).await.unwrap();
    }
    let p =
        json!({"id":J,"revision":get(&db,"job",J).await["revision"],"patch":{"result":"passed"}});
    let mut unknown = p.clone();
    unknown["actor"] = json!(["stranger"]);
    assert!(call(&db, "job.update", unknown).await.is_err());
    admin(&db, "job.update", p).await.unwrap();
    finish(&db, R).await;
    for (method, kind, id, patch) in [
        ("job.update", "job", J, json!({"resume":"Late"})),
        (
            "task.update",
            "task",
            T,
            json!({"handoff":{"context":"Late"}}),
        ),
        ("status.set", "job", J, json!({})),
    ] {
        let p = json!({"id":id,"revision":get(&db,kind,id).await["revision"],"run":R,"patch":patch,"status":"doing","resolved":true});
        assert!(admin(&db, method, p).await.is_err());
    }
    state(&db, "task", T, "paused", json!({})).await.unwrap();
    assert_eq!(get(&db, "task", T).await["record"]["status"], "paused");
    assert_eq!(get(&db, "run", R).await["record"]["result"], "succeeded");
    assert_eq!(
        db.call("run.list", json!({"parent":J})).await.unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn late_evidence_resolves_only_the_named_wait_and_transitions_atomically() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    start(&db, J, R).await.unwrap();
    wait(&db, B).await;
    finish(&db, R).await;
    let before = (
        get(&db, "run", R).await,
        get(&db, "job", J).await,
        get(&db, "ticket", A).await,
    );
    let mut p = evidence(&db, "completed").await;
    p["criteria_met"] = json!(false);
    assert!(admin(&db, "job.accept_evidence", p).await.is_err());
    assert_eq!(
        before,
        (
            get(&db, "run", R).await,
            get(&db, "job", J).await,
            get(&db, "ticket", A).await
        )
    );
    for (key, value) in [
        ("wait_met", json!(false)),
        ("evidence", json!("")),
        ("run_revision", json!(0)),
        ("evidence_run", json!("run-common-99")),
    ] {
        let mut invalid = evidence(&db, "completed").await;
        invalid[key] = value;
        assert!(admin(&db, "job.accept_evidence", invalid).await.is_err());
        assert_eq!(
            before,
            (
                get(&db, "run", R).await,
                get(&db, "job", J).await,
                get(&db, "ticket", A).await
            )
        );
    }
    for status in ["paused", "blocked"] {
        state(&db, "ticket", A, status, json!({})).await.unwrap();
        assert!(
            admin(&db, "job.accept_evidence", evidence(&db, "completed").await)
                .await
                .is_err()
        );
        state(
            &db,
            "ticket",
            A,
            "waiting",
            json!({"release":true,"resolved":true}),
        )
        .await
        .unwrap();
    }
    let mut p = evidence(&db, "doing").await;
    p["actor"] = json!(["outsider"]);
    assert!(call(&db, "job.accept_evidence", p).await.is_err());
    let mut p = evidence(&db, "doing").await;
    p["actor"] = json!(["wkr-common-99"]);
    assert!(call(&db, "job.accept_evidence", p).await.is_err());
    let mut p = evidence(&db, "doing").await;
    p["run"] = json!(R);
    assert!(execution(&db, "job.accept_evidence", p).await.is_err());
    let before = (
        get(&db, "run", R).await,
        get(&db, "job", J).await,
        get(&db, "ticket", A).await,
    );
    for status in ["doing", "completed"] {
        assert!(
            execution(&db, "job.accept_evidence", evidence(&db, status).await)
                .await
                .is_err()
        );
        assert_eq!(before.0, get(&db, "run", R).await);
        assert_eq!(before.1, get(&db, "job", J).await);
        assert_eq!(before.2, get(&db, "ticket", A).await);
    }
    let b = get(&db, "ticket", B).await;
    assert!(
        admin(
            &db,
            "ticket.update",
            json!({"id":B,"revision":b["revision"],"patch":{"depends":[A]}})
        )
        .await
        .is_err()
    );
    start(&db, K, "run-common-2").await.unwrap();
    finish(&db, "run-common-2").await;
    state(
        &db,
        "job",
        K,
        "completed",
        json!({"criteria_met":true,"result":"Verified prerequisite"}),
    )
    .await
    .unwrap();
    execution(&db, "job.accept_evidence", evidence(&db, "completed").await)
        .await
        .unwrap();
    let after = get(&db, "run", R).await;
    assert!(after["record"]["wait"]["resolved"].is_string());
    assert_eq!(after["record"]["result"], before.0["record"]["result"]);
    assert_eq!(after["record"]["ended"], before.0["record"]["ended"]);
    assert_eq!(get(&db, "job", J).await["record"]["status"], "completed");
    assert_eq!(get(&db, "job", J).await["record"]["result"], "approved");
    assert_eq!(get(&db, "ticket", A).await["record"]["status"], "completed");
    assert_eq!(get(&db, "ticket", B).await["record"]["status"], "completed");
    assert!(
        admin(&db, "job.accept_evidence", evidence(&db, "doing").await)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn paused_waits_round_trip_while_unrepresentable_hidden_guards_are_rejected() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    wait(&db, "external approval").await;
    state(&db, "job", J, "paused", json!({})).await.unwrap();
    finish(&db, R).await;
    let value = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    let document = Document::parse(&value).unwrap();
    let directory = std::env::temp_dir().join(format!("ttj-common-{}", uuid::Uuid::new_v4()));
    let paths = document.write_split(&directory).unwrap();
    assert!(Document::new().write_split(&directory).is_err());
    let files: Vec<_> = paths
        .iter()
        .map(|path| Document::read(path).unwrap())
        .collect();
    assert_eq!(Document::merge(files.clone()).unwrap(), document);
    for split in [false, true] {
        let target = database().await;
        if split {
            for file in &files {
                admin(
                    &target,
                    "document.import",
                    json!({"documents":[file.to_value()]}),
                )
                .await
                .unwrap();
            }
        } else {
            admin(&target, "document.import", json!({"documents":[value]}))
                .await
                .unwrap();
        }
        assert_eq!(
            target
                .call("document.export", json!({"project":P}))
                .await
                .unwrap(),
            value
        );
        assert!(
            state(
                &target,
                "job",
                J,
                "doing",
                json!({"release":true,"resolved":true})
            )
            .await
            .is_err()
        );
        state(&target, "job", J, "waiting", json!({"release":true}))
            .await
            .unwrap();
        admin(
            &target,
            "job.accept_evidence",
            evidence(&target, "completed").await,
        )
        .await
        .unwrap();
        assert_eq!(
            get(&target, "ticket", A).await["record"]["status"],
            "completed"
        );
    }
    std::fs::remove_dir_all(directory).unwrap();
    let hidden = database().await;
    seed(&hidden, &[J]).await;
    state(&hidden, "task", T, "waiting", json!({}))
        .await
        .unwrap();
    state(&hidden, "task", T, "paused", json!({}))
        .await
        .unwrap();
    assert!(
        hidden
            .call("document.export", json!({"project":P}))
            .await
            .is_err()
    );
    let blocked = database().await;
    seed(&blocked, &[J]).await;
    state(&blocked, "job", J, "blocked", json!({}))
        .await
        .unwrap();
    state(&blocked, "job", J, "paused", json!({}))
        .await
        .unwrap();
    assert!(
        blocked
            .call("document.export", json!({"project":P}))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn exports_refuse_to_drop_deleted_completion_prerequisites() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    state(&db, "job", K, "canceled", json!({})).await.unwrap();
    let a = get(&db, "ticket", A).await;
    admin(
        &db,
        "ticket.update",
        json!({"id":A,"revision":a["revision"],"patch":{"depends":[B]}}),
    )
    .await
    .unwrap();
    admin(
        &db,
        "ticket.delete",
        json!({"id":B,"revision":get(&db,"ticket",B).await["revision"]}),
    )
    .await
    .unwrap();
    assert!(
        db.call("document.export", json!({"project":P}))
            .await
            .is_err()
    );
    assert_eq!(
        db.call("project.snapshot", json!({"id":P})).await.unwrap()["dependencies"][0]["deleted"],
        true
    );
}

#[tokio::test]
async fn open_run_restoration_and_updates_require_current_job_and_completed_prerequisites() {
    let source = database().await;
    seed(&source, &[J, K]).await;
    let mut later = source
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    later["project"]["tasks"][0]["status"] = json!("doing");
    later["tickets"][0]["status"] = json!("doing");
    later["tickets"][0]["jobs"][1]["status"] = json!("doing");
    later["tickets"][0]["jobs"][1]["runs"] = json!([{"id":R,"started":"2026-01-01T00:00:00Z"}]);
    let target = database().await;
    assert!(
        admin(&target, "document.import", json!({"documents":[later]}))
            .await
            .is_err()
    );
    assert!(target.call("project.get", json!({"id":P})).await.is_err());
    later["tickets"][0]["jobs"][0]["status"] = json!("completed");
    let valid = database().await;
    admin(&valid, "document.import", json!({"documents":[later]}))
        .await
        .unwrap();
    execution(&valid,"run.wait",json!({"id":R,"revision":get(&valid,"run",R).await["revision"],"wait":{"target":"external"}})).await.unwrap();
    finish(&valid, R).await;
    let mut held = later.clone();
    held["tickets"][0]["jobs"][1]["runs"][0]["result"] = json!("interrupted");
    held["tickets"][0]["jobs"][1]["runs"][0]["wait"] = json!({"target":"external approval"});
    let guarded = database().await;
    admin(&guarded, "document.import", json!({"documents":[held]}))
        .await
        .unwrap();
    assert!(start(&guarded, K, "run-common-2").await.is_err());
    let mut prerequisite = later;
    let mut other = ticket(B, &["job-common-3"])["record"].clone();
    other["status"] = json!("todo");
    prerequisite["tickets"].as_array_mut().unwrap().push(other);
    prerequisite["tickets"][0]["depends"] = json!([B]);
    assert!(
        admin(
            &target,
            "document.import",
            json!({"documents":[prerequisite]})
        )
        .await
        .is_err()
    );
    start(&source, J, R).await.unwrap();
    let run = record::Entity::find_by_id(R)
        .one(&source.db)
        .await
        .unwrap()
        .unwrap();
    let mut model: record::ActiveModel = run.into();
    model.parent = Set(Some(K.into()));
    model.update(&source.db).await.unwrap();
    let run = get(&source, "run", R).await;
    assert!(
        execution(
            &source,
            "run.finish",
            json!({"id":R,"revision":run["revision"],"result":"succeeded"})
        )
        .await
        .is_err()
    );
    assert!(execution(&source,"job.update",json!({"id":K,"revision":get(&source,"job",K).await["revision"],"run":R,"patch":{"resume":"Late job"}})).await.is_err());
}
