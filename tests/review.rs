use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
use serde_json::{Value, json};
use ttjcore::{document::Document, entity::record, store::Store};

const P: &str = "pj-review-1";
const T: &str = "tsk-review-1";
const A: &str = "tkt-review-1";
const B: &str = "tkt-review-2";
const J: &str = "job-review-1";
const K: &str = "job-review-2";
const R: &str = "run-review-1";
const S: &str = "ssn-review-1";
const W: &str = "wkr-review-1";

async fn database() -> Store {
    Store::connect("sqlite::memory:", true)
        .await
        .unwrap()
        .with_management_actors(["owner"])
        .unwrap()
}
async fn get(db: &Store, kind: &str, id: &str) -> Value {
    db.call(&format!("{kind}.get"), json!({"id":id}))
        .await
        .unwrap()
}
async fn call(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["reason"] = json!("Verified review operation");
    db.call(method, p).await.map(|v| v["value"].clone())
}
async fn admin(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["mode"] = json!("management");
    p["actor"] = json!(["owner"]);
    call(db, method, p).await
}
async fn execution(db: &Store, method: &str, mut p: Value) -> ttjcore::Result<Value> {
    p["actor"] = json!([W, S]);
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
    json!({"record":{"id":id,"task_id":T,"worker_id":W,"session_id":S,"objective":"Review","jobs":jobs.iter().map(|id| json!({"id":id,"objective":"Check","criteria":["Verified"]})).collect::<Vec<_>>()}})
}
async fn seed(db: &Store, jobs: &[&str]) {
    for (method, p) in [
        (
            "worker.create",
            json!({"record":{"id":W,"name":"Reviewer"}}),
        ),
        ("session.create", json!({"record":{"id":S,"worker_id":W}})),
        ("project.create", json!({"record":{"id":P,"name":"Review"}})),
        (
            "task.create",
            json!({"parent":P,"record":{"id":T,"objective":"Deliver","criteria":["Verified"]}}),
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
async fn work_reads_only_include_active_knowledge_linked_to_the_task_or_ticket() {
    let db = database().await;
    seed(&db, &[J]).await;
    admin(&db, "ticket.create", ticket(B, &[K])).await.unwrap();
    for (id, targets) in [
        ("shared", json!([T, A])),
        ("first", json!([A])),
        ("second", json!([B])),
        ("unlinked", json!([])),
    ] {
        admin(&db,"knowledge.create",json!({"parent":P,"record":{
            "id":id,"content":"Applicable work rule","basis":"Recorded evidence","applies_to":targets
        }})).await.unwrap();
    }
    admin(&db,"knowledge.create",json!({"parent":P,"record":{
        "id":"first-revised","content":"Revised work rule","basis":"New evidence","supersedes":"first"
    }})).await.unwrap();

    let ids = |items: &Value| {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["record"]["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let task_only = db.call("knowledge.list", json!({"task":T})).await.unwrap();
    assert_eq!(ids(&task_only["items"]), ["shared"]);
    let first = db.call("ticket.snapshot", json!({"id":J})).await.unwrap();
    assert_eq!(ids(&first["knowledge"]), ["first-revised", "shared"]);
    let second = db
        .call("knowledge.list", json!({"ticket":B}))
        .await
        .unwrap();
    assert_eq!(ids(&second["items"]), ["second", "shared"]);
    assert_eq!(
        get(&db, "knowledge", "unlinked").await["record"]["id"],
        "unlinked"
    );

    let unlinked = get(&db, "knowledge", "unlinked").await;
    admin(
        &db,
        "knowledge.update",
        json!({"id":"unlinked","revision":unlinked["revision"],
        "patch":{"applies_to":[A]}}),
    )
    .await
    .unwrap();
    let first = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(
        ids(&first["knowledge"]),
        ["first-revised", "shared", "unlinked"]
    );
    let older = get(&db, "knowledge", "first").await;
    assert!(
        admin(
            &db,
            "knowledge.update",
            json!({"id":"first","revision":older["revision"],
        "patch":{"applies_to":[B]}})
        )
        .await
        .is_err()
    );
    admin(
        &db,
        "project.create",
        json!({"record":{"id":"pj-review-2","name":"Other project"}}),
    )
    .await
    .unwrap();
    assert!(
        admin(
            &db,
            "knowledge.create",
            json!({"parent":"pj-review-2","record":{
                "content":"Different project","basis":"Separate source","applies_to":[T]
            }})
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
async fn review_receipt_atomically_appends_once_and_hands_off_to_a_new_session() {
    const NEXT_SESSION: &str = "ssn-review-2";
    let db = database().await;
    seed(&db, &[J]).await;
    assert!(
        get(&db, "ticket", A).await["record"]
            .get("review")
            .is_none()
    );
    let waiting = execution(
        &db,
        "ticket.review_request",
        json!({
            "id":A,"revision":get(&db,"ticket",A).await["revision"],"operation":"request-first"
        }),
    )
    .await
    .unwrap();
    assert_eq!(waiting["record"]["status"], "waiting");
    assert_eq!(waiting["record"]["jobs"][0]["id"], J);
    assert!(
        !waiting["record"]["jobs"][0]
            .as_object()
            .unwrap()
            .contains_key("runs")
    );
    let exported = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    let restored = database().await;
    admin(
        &restored,
        "document.import",
        json!({"documents":[exported]}),
    )
    .await
    .unwrap();
    assert_eq!(
        get(&restored, "ticket", A).await["record"],
        waiting["record"]
    );
    assert!(get(&restored, "job", J).await["started"] == true);
    assert!(
        admin(
            &db,
            "task.update",
            json!({"id":T,"revision":get(&db,"task",T).await["revision"],
        "patch":{"criteria":["Changed acceptance condition"]}})
        )
        .await
        .is_err()
    );

    let receipt = json!({"id":A,"revision":waiting["revision"],"operation":"first-receipt",
        "outcome":"changes_requested","within_scope":true,"evidence":"Two verified findings",
        "jobs":[{"objective":"Fix first finding","criteria":["First finding verified"]},
                {"objective":"Fix second finding","criteria":["Second finding verified"]}]});
    let mut rejected = receipt.clone();
    rejected["within_scope"] = json!(false);
    assert!(
        execution(&db, "ticket.review_result", rejected)
            .await
            .is_err()
    );
    let mut invalid = receipt.clone();
    invalid["jobs"][1]["criteria"] = json!([]);
    assert!(
        execution(&db, "ticket.review_result", invalid)
            .await
            .is_err()
    );
    assert_eq!(get(&db, "ticket", A).await, waiting);

    let (first, retry) = tokio::join!(
        execution(&db, "ticket.review_result", receipt.clone()),
        execution(&db, "ticket.review_result", receipt.clone()),
    );
    let first = first.unwrap();
    assert_eq!(first, retry.unwrap());
    let jobs = first["record"]["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    assert_eq!(jobs[0]["id"], J);
    assert_eq!(jobs[0]["status"], "completed");
    assert_eq!(jobs[1]["objective"], "Fix first finding");
    assert_eq!(jobs[2]["objective"], "Fix second finding");
    let mut second = receipt.clone();
    second["operation"] = json!("second-receipt");
    second["revision"] = first["revision"].clone();
    assert_eq!(
        execution(&db, "ticket.review_result", second)
            .await
            .unwrap_err()
            .code,
        -32010
    );
    let mut changed_retry = receipt;
    changed_retry["evidence"] = json!("Different receipt");
    assert_eq!(
        execution(&db, "ticket.review_result", changed_retry)
            .await
            .unwrap_err()
            .code,
        -32009
    );
    let corrections = &jobs[1..];
    for job in corrections {
        let id = job["id"].as_str().unwrap();
        for status in ["doing", "completed"] {
            execution(&db, "status.set", json!({
                "mode":"session","id":id,"revision":get(&db,"job",id).await["revision"],
                "status":status,"criteria_met":true,"result":"Checked against the original criteria"
            })).await.unwrap();
        }
        assert!(get(&db, "job", id).await["record"].get("runs").is_none());
    }

    let review = json!({"pr":"PR-42","commit":"corrected-commit","findings":[
        {"finding":"First","response":"Fixed the first finding","verification":"First check passed"},
        {"finding":"Second","response":"Fixed the second finding","verification":"Second check passed"}
    ],"next_check":"Confirm the corrected commit in re-review"});
    let completed = get(&db, "ticket", A).await;
    assert_eq!(completed["record"]["status"], "completed");
    let task = get(&db, "task", T).await;
    let other_handoff = json!({"context":"Unrelated scope pending"});
    admin(
        &db,
        "task.update",
        json!({"id":T,"revision":task["revision"],
            "patch":{"handoff":other_handoff,"handoffs":[{"context":"Another pending handoff"}]}
        }),
    )
    .await
    .unwrap();

    admin(
        &db,
        "session.create",
        json!({"record":{"id":NEXT_SESSION,"worker_id":W}}),
    )
    .await
    .unwrap();
    let mut next = ticket(B, &["job-review-9"]);
    next["record"]["rereview_of"] = json!(A);
    let mut same_session = next.clone();
    same_session["record"]["id"] = json!("tkt-review-3");
    same_session["record"]["jobs"][0]["id"] = json!("job-review-8");
    let same_session = admin(&db, "ticket.create", same_session).await.unwrap();
    next["record"]["session_id"] = json!(NEXT_SESSION);
    let next = admin(&db, "ticket.create", next).await.unwrap();
    let request = json!({"id":B,"revision":next["revision"],
        "operation":"request-rereview","actor":[W,NEXT_SESSION]});
    assert!(
        call(&db, "ticket.review_request", request.clone())
            .await
            .is_err()
    );
    execution(&db, "ticket.review_handoff", json!({"id":A,"revision":completed["revision"],
        "task_revision":get(&db,"task",T).await["revision"],"operation":"save-handoff","review":review
    })).await.unwrap();
    assert!(
        execution(
            &db,
            "ticket.review_request",
            json!({"id":"tkt-review-3",
        "revision":same_session["revision"],"operation":"wrong-session"})
        )
        .await
        .is_err()
    );
    let snapshot = db
        .call("ticket.snapshot", json!({"id":"job-review-9"}))
        .await
        .unwrap();
    assert_eq!(snapshot["ticket"]["record"]["id"], B);
    assert_eq!(snapshot["job"]["record"]["id"], "job-review-9");
    let relevant = &snapshot["task"]["record"]["handoffs"];
    assert_eq!(relevant.as_array().unwrap().len(), 1);
    assert_eq!(relevant[0]["review"], review);
    let task = get(&db, "task", T).await;
    let handoffs = &task["record"]["handoffs"];
    assert_eq!(handoffs.as_array().unwrap().len(), 3);
    assert_eq!(handoffs[1], other_handoff);
    assert_eq!(handoffs[2]["review"], review);
    let exported = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    let restored = database().await;
    admin(
        &restored,
        "document.import",
        json!({"documents":[exported]}),
    )
    .await
    .unwrap();
    assert_eq!(
        get(&restored, "ticket", A).await["record"],
        completed["record"]
    );
    assert_eq!(
        get(&restored, "task", T).await["record"]["handoffs"],
        *handoffs
    );
    assert!(
        call(
            &db,
            "run.start",
            json!({"actor":[W,NEXT_SESSION],"job":"job-review-9",
        "revision":snapshot["job"]["revision"]})
        )
        .await
        .is_err()
    );
    let next = call(&db, "ticket.review_request", request).await.unwrap();
    assert_eq!(next["record"]["status"], "waiting");
    let updated = get(&db, "task", T).await;
    let updated_handoffs = &updated["record"]["handoffs"];
    assert_eq!(updated_handoffs[0], handoffs[0]);
    assert_eq!(updated_handoffs[1], other_handoff);
    assert_eq!(updated_handoffs[2]["received_by_ticket_id"], B);
    let accepted = db.call("ticket.snapshot", json!({"id":B})).await.unwrap();
    assert_eq!(
        accepted["task"]["record"]["handoffs"],
        json!([updated_handoffs[2]])
    );
    let other = db
        .call("ticket.snapshot", json!({"id":"tkt-review-3"}))
        .await
        .unwrap();
    assert!(other["task"]["record"].get("handoffs").is_none());
}

#[tokio::test]
async fn snapshot_only_returns_handoffs_for_the_requested_ticket_or_job() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    let task = get(&db, "task", T).await;
    let ticket_handoff = json!({"current_ticket_id":A,"context":"Ticket-level work"});
    let job_handoff = json!({"current_job_id":J,"context":"First Job"});
    let other_job = json!({"current_ticket_id":A,"current_job_id":K,"context":"Second Job"});
    admin(&db,"task.update",json!({"id":T,"revision":task["revision"],
        "patch":{"handoff":job_handoff,"handoffs":[ticket_handoff,other_job,{"context":"Unassigned"}]}
    })).await.unwrap();
    let ticket_view = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(
        ticket_view["task"]["record"]["handoffs"],
        json!([ticket_handoff, other_job, job_handoff])
    );
    let job_view = db.call("ticket.snapshot", json!({"id":K})).await.unwrap();
    assert_eq!(
        job_view["task"]["record"]["handoffs"],
        json!([ticket_handoff, other_job])
    );
    assert!(job_view["task"]["record"].get("handoff").is_none());
}

#[tokio::test]
async fn ordinary_handoff_reaches_its_target_ticket_and_session() {
    let db = database().await;
    seed(&db, &[J]).await;
    let next_session = "ssn-review-2";
    admin(
        &db,
        "session.create",
        json!({"record":{"id":next_session,"worker_id":W}}),
    )
    .await
    .unwrap();
    let mut target = ticket(B, &[K]);
    target["record"]["session_id"] = json!(next_session);
    admin(&db, "ticket.create", target).await.unwrap();
    let other = "tkt-review-3";
    admin(&db, "ticket.create", ticket(other, &["job-review-3"]))
        .await
        .unwrap();
    let note = json!({"current_ticket_id":A,"current_job_id":J,"target_ticket_id":B,
        "context":"Continue checking the recovered files","stop_position":"Before checksum verification"});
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
    assert_eq!(target["ticket"]["record"]["session_id"], next_session);
    assert_eq!(target["task"]["record"]["handoffs"], json!([note]));
    let other = db
        .call("ticket.snapshot", json!({"id":other}))
        .await
        .unwrap();
    assert_eq!(
        other["task"]["record"]["handoffs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        other["task"]["record"]["handoffs"][0]["context"],
        "Another scope"
    );
}

#[tokio::test]
async fn first_review_approval_closes_the_ticket_without_correction_jobs() {
    let db = database().await;
    seed(&db, &[J]).await;
    let requested = execution(
        &db,
        "ticket.review_request",
        json!({"id":A,
        "revision":get(&db,"ticket",A).await["revision"],"operation":"request"}),
    )
    .await
    .unwrap();
    let approved = json!({"id":A,"revision":requested["revision"],"operation":"approval",
        "outcome":"approved","evidence":"Verified first approval"});
    let mut with_jobs = approved.clone();
    with_jobs["jobs"] = json!([{"objective":"Unexpected correction","criteria":["Verified"]}]);
    assert!(
        execution(&db, "ticket.review_result", with_jobs)
            .await
            .is_err()
    );
    let result = execution(&db, "ticket.review_result", approved.clone())
        .await
        .unwrap();
    assert_eq!(
        result,
        execution(&db, "ticket.review_result", approved)
            .await
            .unwrap()
    );
    assert_eq!(result["record"]["status"], "completed");
    assert_eq!(result["record"]["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(result["record"]["review"]["outcome"], "approved");
    assert!(get(&db, "task", T).await["record"].get("handoff").is_none());
    assert_eq!(get(&db, "task", T).await["record"]["status"], "doing");
}

#[tokio::test]
async fn review_with_only_out_of_scope_findings_does_not_extend_the_plan() {
    let db = database().await;
    seed(&db, &[J]).await;
    let requested = execution(
        &db,
        "ticket.review_request",
        json!({"id":A,
            "revision":get(&db,"ticket",A).await["revision"],"operation":"out-of-scope-request"
        }),
    )
    .await
    .unwrap();
    let result = execution(
        &db,
        "ticket.review_result",
        json!({"id":A,
            "revision":requested["revision"],"operation":"out-of-scope-receipt",
            "outcome":"changes_requested","evidence":"The requested addition is outside this Ticket"
        }),
    )
    .await
    .unwrap();
    assert_eq!(result["record"]["status"], "completed");
    assert_eq!(result["record"]["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(get(&db, "task", T).await["record"]["status"], "doing");
}

#[tokio::test]
async fn progress_is_run_telemetry_with_atomic_snapshots_and_no_document_fields() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    let document = db
        .call("document.export", json!({"project":P}))
        .await
        .unwrap();
    let p = json!({"operation":"progress-once","id":R,"revision":get(&db,"run",R).await["revision"],"percent":37,"message":"検証中"});
    let first = execution(&db, "run.progress", p.clone()).await.unwrap();
    let before_replay = snapshot(&db).await;
    assert_eq!(execution(&db, "run.progress", p).await.unwrap(), first);
    assert_eq!(snapshot(&db).await, before_replay);
    assert_eq!(first["progress"], json!({"percent":37,"message":"検証中"}));
    assert!(first["record"].get("progress").is_none());
    assert!(first["constraints"].get("progress").is_none());
    let current = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(current["run"], first);
    assert_eq!(current["job"]["record"]["id"], J);
    assert_eq!(current["task"]["record"]["id"], T);
    assert_eq!(current["project_id"], P);
    assert_eq!(current["cursor"], before_replay["cursor"]);
    assert_eq!(
        db.call("document.export", json!({"project":P}))
            .await
            .unwrap(),
        document
    );
    for (patch, expected) in [
        (
            json!({"percent":100}),
            json!({"percent":100,"message":"検証中"}),
        ),
        (json!({"message":null}), json!({"percent":100})),
        (json!({"percent":null}), Value::Null),
    ] {
        let mut p = json!({"id":R,"revision":get(&db,"run",R).await["revision"]});
        for (key, value) in patch.as_object().unwrap() {
            p[key] = value.clone();
        }
        let result = execution(&db, "run.progress", p).await.unwrap();
        assert_eq!(result["progress"], expected);
        assert_eq!(get(&db, "job", J).await["record"]["status"], "doing");
        assert_eq!(get(&db, "ticket", A).await["record"]["status"], "doing");
    }
    let events = db
        .call("events.list", json!({"cursor":0,"project":P}))
        .await
        .unwrap();
    assert_eq!(
        events["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["event"] == "run.progress_changed")
            .count(),
        4
    );
}

#[tokio::test]
async fn progress_rejections_are_unchanged_and_retries_do_not_inherit_telemetry() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    for patch in [
        json!({}),
        json!({"percent":-1}),
        json!({"percent":101}),
        json!({"percent":1.5}),
        json!({"percent":true}),
        json!({"message":""}),
        json!({"message":"line\nbreak"}),
        json!({"message":"\u{009b}"}),
        json!({"message":"あ".repeat(683)}),
        json!({"mode":"management","percent":10}),
    ] {
        let before = (snapshot(&db).await, get(&db, "run", R).await);
        let mut p = json!({"id":R,"revision":before.1["revision"]});
        for (key, value) in patch.as_object().unwrap() {
            p[key] = value.clone();
        }
        assert!(execution(&db, "run.progress", p).await.is_err());
        assert_eq!(before, (snapshot(&db).await, get(&db, "run", R).await));
    }
    let mut p = json!({"id":R,"revision":get(&db,"run",R).await["revision"],"percent":40});
    let before = snapshot(&db).await;
    p["actor"] = json!([W, "ssn-review-2"]);
    assert!(call(&db, "run.progress", p).await.is_err());
    assert_eq!(before, snapshot(&db).await);
    assert!(
        admin(
            &db,
            "run.progress",
            json!({"id":R,"revision":get(&db,"run",R).await["revision"],"percent":40})
        )
        .await
        .is_err()
    );
    execution(&db,"run.progress",json!({"id":R,"revision":get(&db,"run",R).await["revision"],"percent":40,"message":"First attempt"})).await.unwrap();
    let before = snapshot(&db).await;
    assert!(
        execution(
            &db,
            "run.progress",
            json!({"id":R,"revision":0,"percent":41})
        )
        .await
        .is_err()
    );
    assert_eq!(before, snapshot(&db).await);
    state(&db, "task", T, "paused", json!({})).await.unwrap();
    execution(
        &db,
        "run.progress",
        json!({"id":R,"revision":get(&db,"run",R).await["revision"],"message":"Stopping safely"}),
    )
    .await
    .unwrap();
    assert_eq!(get(&db, "task", T).await["record"]["status"], "paused");
    finish(&db, R).await;
    let before = snapshot(&db).await;
    assert!(
        execution(
            &db,
            "run.progress",
            json!({"id":R,"revision":get(&db,"run",R).await["revision"],"percent":80})
        )
        .await
        .is_err()
    );
    assert_eq!(before, snapshot(&db).await);
    state(&db, "task", T, "doing", json!({"release":true}))
        .await
        .unwrap();
    start(&db, J, "run-review-2").await.unwrap();
    let current = db.call("ticket.snapshot", json!({"id":A})).await.unwrap();
    assert_eq!(current["run"]["record"]["id"], "run-review-2");
    assert!(current["run"].get("progress").is_none());
    admin(&db,"session.update",json!({"id":S,"revision":get(&db,"session",S).await["revision"],"patch":{"ended":"2026-11-24T00:00:00Z"}})).await.unwrap();
    let before = snapshot(&db).await;
    assert!(
        execution(
            &db,
            "run.progress",
            json!({"id":"run-review-2","revision":current["run"]["revision"],"percent":1})
        )
        .await
        .is_err()
    );
    assert_eq!(before, snapshot(&db).await);
}

#[tokio::test]
async fn execution_handoff_matches_its_ticket_job_worker_and_session() {
    let db = database().await;
    seed(&db, &[J, K]).await;
    admin(&db, "ticket.create", ticket(B, &["job-review-3"]))
        .await
        .unwrap();
    start(&db, J, R).await.unwrap();
    start(&db, "job-review-3", "run-review-2").await.unwrap();
    let valid = json!({"current_ticket_id":A,"current_job_id":J,"worker_id":W,"session_id":S,"context":"Current work"});
    for (field, wrong) in [
        ("current_ticket_id", B),
        ("current_job_id", K),
        ("worker_id", "wkr-review-2"),
        ("session_id", "ssn-review-2"),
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
    let other =
        json!({"current_ticket_id":B,"current_job_id":"job-review-3","worker_id":W,"session_id":S});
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
        get(&db, "run", "run-review-2").await["active"]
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
    assert!(start(&db, J, "run-review-2").await.is_err());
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
        ticket("tkt-review-3", &["job-review-3"]),
    )
    .await
    .unwrap();
    state(
        &db,
        "ticket",
        "tkt-review-3",
        "canceled",
        json!({"cancel_reason":"Scope canceled"}),
    )
    .await
    .unwrap();
    for target in [B, "tkt-review-3", "tkt-review-99"] {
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
async fn work_changes_require_live_execution_or_explicit_authorized_management() {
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
        assert!(execution(&db, method, p.clone()).await.is_err());
        p["run"] = json!(R);
        p["actor"] = json!([W, "ssn-review-2"]);
        assert!(call(&db, method, p.clone()).await.is_err());
        p["actor"] = json!(["stranger"]);
        assert!(call(&db, method, p.clone()).await.is_err());
        execution(&db, method, p).await.unwrap();
    }
    let p =
        json!({"id":J,"revision":get(&db,"job",J).await["revision"],"patch":{"result":"passed"}});
    let mut unknown = p.clone();
    unknown["mode"] = json!("management");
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
        assert!(execution(&db, method, p.clone()).await.is_err());
        assert!(admin(&db, method, p).await.is_err());
    }
    let no_grant = Store::connect("sqlite::memory:", true)
        .await
        .unwrap()
        .with_management_actors(std::iter::empty::<String>())
        .unwrap();
    seed(&no_grant, &[J]).await;
    assert!(
        state(&no_grant, "job", J, "canceled", json!({}))
            .await
            .is_err()
    );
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
async fn ended_sessions_cannot_start_retry_or_reopen_and_new_tickets_still_work() {
    let db = database().await;
    seed(&db, &[J]).await;
    start(&db, J, R).await.unwrap();
    finish(&db, R).await;
    start(&db, J, "run-review-2").await.unwrap();
    finish(&db, "run-review-2").await;
    let session = get(&db, "session", S).await;
    admin(
        &db,
        "session.update",
        json!({"id":S,"revision":session["revision"],"patch":{"ended":"2026-01-01T01:00:00Z"}}),
    )
    .await
    .unwrap();
    assert!(start(&db, J, "run-review-3").await.is_err());
    let session = get(&db, "session", S).await;
    assert!(
        admin(
            &db,
            "session.update",
            json!({"id":S,"revision":session["revision"],"patch":{"ended":null}})
        )
        .await
        .is_err()
    );
    state(
        &db,
        "ticket",
        A,
        "canceled",
        json!({"cancel_reason":"Session ended after confirmed stop"}),
    )
    .await
    .unwrap();
    admin(
        &db,
        "session.create",
        json!({"record":{"id":"ssn-review-2","worker_id":W}}),
    )
    .await
    .unwrap();
    let mut next = ticket(B, &[K]);
    next["record"]["session_id"] = json!("ssn-review-2");
    next["record"]["refs"] = json!([{"ticket_id":A,"kind":"rerun_of","note":"Previous execution stopped and effects verified"}]);
    admin(&db, "ticket.create", next).await.unwrap();
    call(&db,"run.start",json!({"actor":[W,"ssn-review-2"],"job":K,"revision":get(&db,"job",K).await["revision"],"safety":"Previous execution stopped and effects verified"})).await.unwrap();
    let fresh = database().await;
    seed(&fresh, &[J]).await;
    admin(&fresh,"session.update",json!({"id":S,"revision":get(&fresh,"session",S).await["revision"],"patch":{"ended":"2026-01-01T01:00:00Z"}})).await.unwrap();
    assert!(start(&fresh, J, R).await.is_err());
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
        ("evidence_run", json!("run-review-99")),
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
    p["mode"] = json!("management");
    assert!(call(&db, "job.accept_evidence", p).await.is_err());
    let mut p = evidence(&db, "doing").await;
    p["actor"] = json!([W, "ssn-review-2"]);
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
    start(&db, K, "run-review-2").await.unwrap();
    finish(&db, "run-review-2").await;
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
    let directory = std::env::temp_dir().join(format!("ttj-review-{}", uuid::Uuid::new_v4()));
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
    assert!(start(&guarded, K, "run-review-2").await.is_err());
    let mut ended = later.clone();
    ended["sessions"][0]["ended"] = json!("2026-01-01T01:00:00Z");
    assert!(
        admin(&target, "document.import", json!({"documents":[ended]}))
            .await
            .is_err()
    );
    let mut prerequisite = later;
    let mut other = ticket(B, &["job-review-3"])["record"].clone();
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
