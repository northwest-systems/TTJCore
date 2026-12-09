use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
    time::Duration,
};
use ttjcore::{PROTOCOL_VERSION, context, ipc, store::Store};

const PROJECT: &str = "pj-ctx001-1";
const WORKER_A: &str = "wkr-ctxworka1";
const WORKER_B: &str = "wkr-ctxworkb2";

struct TempProfile(PathBuf);

impl TempProfile {
    fn new(label: &str) -> Self {
        // macOS temporary directories can exceed the Unix socket path limit.
        #[cfg(unix)]
        let root = PathBuf::from("/tmp");
        #[cfg(windows)]
        let root = std::env::temp_dir();
        let short = &uuid::Uuid::new_v4().simple().to_string()[..12];
        let dir = root.join(format!("ttj-ctx-{label}-{short}"));
        ipc::prepare_home(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_cli(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ttjcore"))
        .arg("--home")
        .arg(home)
        .args(args)
        .output()
        .unwrap()
}

async fn start_server(home: &Path) -> (Arc<Store>, tokio::task::JoinHandle<()>) {
    let db_path = home.join("core.sqlite");
    let url = format!("sqlite://{}?mode=rwc", db_path.to_string_lossy().replace('\\', "/"));
    let store = Arc::new(Store::connect(&url, true).await.unwrap().with_home(home.to_path_buf()));
    for (method, id, name) in [
        ("project.create", PROJECT, "Context Demo Project"),
        ("worker.create", WORKER_A, "Worker Alpha"),
        ("worker.create", WORKER_B, "Worker Beta"),
    ] {
        store
            .call(
                method,
                json!({"actor":["operator"],"record":{"id":id,"name":name}}),
            )
            .await
            .unwrap();
    }
    let server_store = Arc::clone(&store);
    let server_home = home.to_path_buf();
    let handle = tokio::spawn(async move {
        let _ = ipc::serve(server_store, server_home).await;
    });
    for _ in 0..80 {
        let probe = ipc::call(
            home,
            json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":"rpc.discover","params":{}}),
        )
        .await;
        if probe.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    (store, handle)
}

async fn create_task(store: &Store, title: &str) -> String {
    store
        .call(
            "task.create",
            json!({
                "actor":["operator"],
                "parent":PROJECT,
                "record":{"title":title,"criteria":[format!("{title} done")]}
            }),
        )
        .await
        .unwrap()["value"]["record"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn create_ticket(
    store: &Store,
    task_id: &str,
    worker: &str,
    title: &str,
    jobs: Value,
    depends: Vec<&str>,
    knowledges: Vec<&str>,
) -> (String, Vec<String>) {
    let mut record = json!({
        "task": task_id,
        "worker": worker,
        "title": title,
        "jobs": jobs,
    });
    if !depends.is_empty() {
        record["depends"] = json!(depends);
    }
    if !knowledges.is_empty() {
        record["knowledges"] = json!(knowledges);
    }
    let res = store
        .call("ticket.create", json!({"actor":["operator"],"record":record}))
        .await
        .unwrap();
    let ticket_id = res["value"]["record"]["id"].as_str().unwrap().to_owned();
    let job_ids = res["value"]["record"]["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["id"].as_str().unwrap().to_owned())
        .collect();
    (ticket_id, job_ids)
}

async fn set_job_status(store: &Store, worker: &str, job_id: &str, status: &str, extra: Value) {
    let current = store
        .call("job.get", json!({"id": job_id, "summary": true}))
        .await
        .unwrap();
    let mut params = json!({
        "actor": [worker],
        "id": job_id,
        "revision": current["revision"],
        "status": status,
    });
    if let Some(map) = extra.as_object() {
        for (k, v) in map {
            params[k] = v.clone();
        }
    }
    store.call("status.set", params).await.unwrap();
}

#[test]
fn context_mode_cli_persists_without_touching_config_and_rejects_invalid() {
    let profile = TempProfile::new("cli-offline");

    // Help works without IPC
    let help = run_cli(profile.path(), &["work", "context-mode", "--help"]);
    assert!(help.status.success());
    let help_text = String::from_utf8(help.stdout).unwrap();
    assert!(help_text.starts_with("Usage: ttjcore work context-mode [off|ticket|job] [--json]"));

    // Default when preferences.json does not exist is off
    let out = run_cli(profile.path(), &["work", "context-mode"]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "off");
    assert!(!profile.path().join("config.json").exists());

    // Set to ticket and verify persistence + --json output
    let set_ticket = run_cli(profile.path(), &["work", "context-mode", "ticket", "--json"]);
    assert!(set_ticket.status.success());
    let parsed: Value = serde_json::from_slice(&set_ticket.stdout).unwrap();
    assert_eq!(parsed["context_mode"], "ticket");
    assert!(profile.path().join(context::PREFERENCES_FILE).exists());
    assert!(!profile.path().join("config.json").exists());

    // Invalid value is rejected without changing persisted mode
    let invalid = run_cli(profile.path(), &["work", "context-mode", "invalid"]);
    assert_eq!(invalid.status.code(), Some(1));
    assert_eq!(
        context::read_mode(profile.path()).unwrap(),
        context::ContextMode::Ticket
    );

    // Switch to job and back to off
    assert!(run_cli(profile.path(), &["work", "context-mode", "job"]).status.success());
    assert_eq!(
        context::read_mode(profile.path()).unwrap(),
        context::ContextMode::Job
    );
    assert!(run_cli(profile.path(), &["work", "context-mode", "off"]).status.success());
    assert_eq!(
        context::read_mode(profile.path()).unwrap(),
        context::ContextMode::Off
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rpc_and_cli_share_mode_without_restart_and_do_not_mutate_records() {
    let profile = TempProfile::new("rpc-sync");
    let (store, handle) = start_server(profile.path()).await;

    // rpc.discover registers context.* methods
    let disc = store.call("rpc.discover", json!({})).await.unwrap();
    let names: Vec<_> = disc["methods"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();
    for expected in [
        "context.get",
        "context.set",
        "context.transition",
        "context.resume",
    ] {
        assert!(names.contains(&expected), "missing {expected} in rpc.discover");
    }

    let task = create_task(&store, "Stable task").await;
    let (tkt, jobs) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Stable ticket",
        json!([{"title":"Job 1","criteria":["c1"]}]),
        vec![],
        vec![],
    )
    .await;
    let before_cursor = store.call("events.list", json!({})).await.unwrap()["cursor"].clone();
    let before_ticket = store.call("ticket.get", json!({"id": tkt})).await.unwrap();
    let before_job = store.call("job.get", json!({"id": jobs[0]})).await.unwrap();

    // Default via RPC
    let resp = ipc::call(
        profile.path(),
        json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":"context.get","params":{}}),
    )
    .await
    .unwrap();
    assert_eq!(resp["result"]["context_mode"], "off");

    // Set via RPC -> immediately visible via CLI without restarting Core
    let set_resp = ipc::call(
        profile.path(),
        json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":2,"method":"context.set","params":{"context_mode":"ticket"}}),
    )
    .await
    .unwrap();
    assert_eq!(set_resp["result"]["context_mode"], "ticket");
    let cli_read = run_cli(profile.path(), &["work", "context-mode"]);
    assert_eq!(String::from_utf8(cli_read.stdout).unwrap().trim(), "ticket");

    // Invalid RPC value rejected without altering stored value
    let bad = ipc::call(
        profile.path(),
        json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":3,"method":"context.set","params":{"context_mode":"bogus"}}),
    )
    .await
    .unwrap();
    assert!(bad.get("error").is_some());
    assert_eq!(
        context::read_mode(profile.path()).unwrap(),
        context::ContextMode::Ticket
    );

    // Set via CLI -> immediately visible via RPC without restarting Core
    assert!(run_cli(profile.path(), &["work", "context-mode", "job"]).status.success());
    let rpc_read = ipc::call(
        profile.path(),
        json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":4,"method":"context.get","params":{}}),
    )
    .await
    .unwrap();
    assert_eq!(rpc_read["result"]["context_mode"], "job");

    // Mode changes never mutate TTJ records or history cursor
    assert_eq!(
        store.call("events.list", json!({})).await.unwrap()["cursor"],
        before_cursor
    );
    assert_eq!(
        store.call("ticket.get", json!({"id": tkt})).await.unwrap(),
        before_ticket
    );
    assert_eq!(
        store.call("job.get", json!({"id": jobs[0]})).await.unwrap(),
        before_job
    );

    let _ = ipc::stop(profile.path()).await;
    let _ = handle.await;
}

#[tokio::test]
async fn transition_matrix_resume_prompt_and_deduplication() {
    let profile = TempProfile::new("matrix");
    let (store, handle) = start_server(profile.path()).await;

    // Create knowledge to verify resume prompt does NOT expand full knowledge text
    let secret_knw = "SECRET_KNOWLEDGE_BODY_SHOULD_NOT_BE_IN_RESUME_PROMPT";
    let knw_id = store
        .call(
            "knowledge.create",
            json!({"actor":["operator"],"parent":PROJECT,"record":{"content":secret_knw}}),
        )
        .await
        .unwrap()["value"]["record"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let task = create_task(&store, "Main feature").await;
    let (tkt1, tkt1_jobs) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Ticket One",
        json!([
            {"title":"Step 1","criteria":["s1"]},
            {"title":"Step 2","criteria":["s2"]}
        ]),
        vec![],
        vec![&knw_id],
    )
    .await;
    let (tkt2, tkt2_jobs) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Ticket Two",
        json!([{"title":"Follow-up","criteria":["f1"]}]),
        vec![&tkt1],
        vec![&knw_id],
    )
    .await;

    // Start and complete first job of Ticket One
    set_job_status(&store, WORKER_A, &tkt1_jobs[0], "doing", json!({})).await;
    set_job_status(
        &store,
        WORKER_A,
        &tkt1_jobs[0],
        "completed",
        json!({"result":"step 1 ok"}),
    )
    .await;

    // Same-ticket next job: off=false, ticket=false, job=true
    for (mode, expect_propose) in [("off", false), ("ticket", false), ("job", true)] {
        context::write_mode(profile.path(), context::ContextMode::parse(mode).unwrap()).unwrap();
        let tr = store
            .call(
                "context.transition",
                json!({"id": tkt1_jobs[0], "actor": WORKER_A}),
            )
            .await
            .unwrap();
        assert_eq!(tr["should_propose"], expect_propose, "mode={mode}");
        if expect_propose {
            assert_eq!(tr["boundary"], "job");
            assert_eq!(tr["selection"], "unique");
            assert_eq!(tr["next"]["job_id"], tkt1_jobs[1]);
            assert_eq!(tr["next"]["ticket_id"], tkt1);
            assert_eq!(tr["next"]["worker"], WORKER_A);
            let prompt = tr["next"]["resume_prompt"].as_str().unwrap();
            assert!(prompt.contains(&format!("Worker: {WORKER_A}")));
            assert!(prompt.contains(&format!("Ticket: {tkt1}")));
            assert!(prompt.contains(&format!("Job: {}", tkt1_jobs[1])));
            assert!(prompt.contains(&format!("work brief {}", tkt1_jobs[1])));
            assert!(prompt.contains("--home "));
            assert!(!prompt.contains(secret_knw));
            assert!(!prompt.contains("Ticket Two"));
            assert!(!prompt.contains("Context Demo Project"));
            assert!(tr["next"]["brief_size"]["chars"].as_u64().unwrap() > 0);
            assert!(tr["next"]["brief_size"]["bytes"].as_u64().unwrap() > 0);
        }
    }

    // Non-completion states (paused/waiting/blocked/run) never propose even in job mode
    context::write_mode(profile.path(), context::ContextMode::Job).unwrap();
    set_job_status(&store, WORKER_A, &tkt1_jobs[1], "doing", json!({})).await;
    let job_rev = store
        .call("job.get", json!({"id": tkt1_jobs[1], "summary": true}))
        .await
        .unwrap()["revision"]
        .clone();
    let run_id = store
        .call(
            "run.start",
            json!({"actor":[WORKER_A],"job":tkt1_jobs[1],"revision":job_rev}),
        )
        .await
        .unwrap()["value"]["run"]["record"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let run_rev = store
        .call("run.get", json!({"id": run_id, "summary": true}))
        .await
        .unwrap()["revision"]
        .clone();
    store
        .call(
            "run.finish",
            json!({"actor":[WORKER_A],"id":run_id,"revision":run_rev,"result":"run done"}),
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .call("context.transition", json!({"id": run_id}))
            .await
            .unwrap()["should_propose"],
        false
    );

    set_job_status(
        &store,
        WORKER_A,
        &tkt1_jobs[1],
        "blocked",
        json!({"block":"external","reason":"waiting external"}),
    )
    .await;
    assert_eq!(
        store
            .call("context.transition", json!({"id": tkt1_jobs[1]}))
            .await
            .unwrap()["should_propose"],
        false
    );

    // Resume and complete final job -> Ticket One completes and Ticket Two unblocks!
    set_job_status(
        &store,
        WORKER_A,
        &tkt1_jobs[1],
        "doing",
        json!({"resolved":true}),
    )
    .await;
    set_job_status(
        &store,
        WORKER_A,
        &tkt1_jobs[1],
        "completed",
        json!({"result":"step 2 ok"}),
    )
    .await;

    // Deduplication: final job ID and completed ticket ID yield identical ticket boundary & dedupe_key
    for mode in ["ticket", "job"] {
        context::write_mode(profile.path(), context::ContextMode::parse(mode).unwrap()).unwrap();
        let from_job = store
            .call(
                "context.transition",
                json!({"id": tkt1_jobs[1], "actor": WORKER_A}),
            )
            .await
            .unwrap();
        let from_ticket = store
            .call(
                "context.transition",
                json!({"id": tkt1, "actor": WORKER_A}),
            )
            .await
            .unwrap();
        assert_eq!(from_job["should_propose"], true);
        assert_eq!(from_job["boundary"], "ticket");
        assert_eq!(from_job["next"]["ticket_id"], tkt2);
        assert_eq!(from_job["next"]["job_id"], tkt2_jobs[0]);
        assert_eq!(from_job["dedupe_key"], from_ticket["dedupe_key"]);
        assert_eq!(from_job["boundary"], from_ticket["boundary"]);
        assert_eq!(from_job["next"], from_ticket["next"]);
    }

    // Wrong actor (execution authority check) -> no proposal
    let wrong_actor = store
        .call(
            "context.transition",
            json!({"id": tkt1, "actor": WORKER_B}),
        )
        .await
        .unwrap();
    assert_eq!(wrong_actor["should_propose"], false);

    // Complete Ticket Two -> no next runnable work left -> no proposal in any mode
    set_job_status(&store, WORKER_A, &tkt2_jobs[0], "doing", json!({})).await;
    set_job_status(
        &store,
        WORKER_A,
        &tkt2_jobs[0],
        "completed",
        json!({"result":"all done"}),
    )
    .await;
    for mode in ["off", "ticket", "job"] {
        context::write_mode(profile.path(), context::ContextMode::parse(mode).unwrap()).unwrap();
        let tr = store
            .call(
                "context.transition",
                json!({"id": tkt2_jobs[0], "actor": WORKER_A}),
            )
            .await
            .unwrap();
        assert_eq!(tr["should_propose"], false);
    }

    let _ = ipc::stop(profile.path()).await;
    let _ = handle.await;
}

#[tokio::test]
async fn ambiguous_next_tickets_returns_candidates_without_picking_and_resume_works() {
    let profile = TempProfile::new("ambiguous");
    let (store, handle) = start_server(profile.path()).await;
    context::write_mode(profile.path(), context::ContextMode::Ticket).unwrap();

    let task = create_task(&store, "Fan-out task").await;
    let (tkt0, jobs0) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Root Ticket",
        json!([{"title":"Init","criteria":["ok"]}]),
        vec![],
        vec![],
    )
    .await;
    let (tkt_a, _) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Branch A",
        json!([{"title":"Work A","criteria":["a"]}]),
        vec![&tkt0],
        vec![],
    )
    .await;
    let (tkt_b, _) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Branch B",
        json!([{"title":"Work B","criteria":["b"]}]),
        vec![&tkt0],
        vec![],
    )
    .await;

    set_job_status(&store, WORKER_A, &jobs0[0], "doing", json!({})).await;
    set_job_status(
        &store,
        WORKER_A,
        &jobs0[0],
        "completed",
        json!({"result":"root done"}),
    )
    .await;

    let tr = store
        .call("context.transition", json!({"id": tkt0, "actor": WORKER_A}))
        .await
        .unwrap();
    assert_eq!(tr["should_propose"], true);
    assert_eq!(tr["selection"], "ambiguous");
    assert!(tr["next"].is_null());
    let cand_ids: Vec<_> = tr["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["ticket_id"].as_str().unwrap())
        .collect();
    assert_eq!(cand_ids.len(), 2);
    assert!(cand_ids.contains(&tkt_a.as_str()));
    assert!(cand_ids.contains(&tkt_b.as_str()));

    // context.resume generates prompt + brief_size for a user-chosen candidate
    let resume = store
        .call("context.resume", json!({"id": tkt_a}))
        .await
        .unwrap();
    assert_eq!(resume["ticket_id"], tkt_a);
    assert_eq!(resume["worker"], WORKER_A);
    assert!(resume["resume_prompt"].as_str().unwrap().contains(&tkt_a));
    assert!(resume["brief_size"]["bytes"].as_u64().unwrap() > 0);

    let _ = ipc::stop(profile.path()).await;
    let _ = handle.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_done_cli_stays_silent_in_off_and_proposes_when_enabled() {
    let profile = TempProfile::new("work-done-cli");
    let (store, handle) = start_server(profile.path()).await;

    let task = create_task(&store, "CLI flow").await;
    let (tkt1, jobs1) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "First Ticket",
        json!([
            {"title":"Job A","criteria":["a"]},
            {"title":"Job B","criteria":["b"]},
            {"title":"Job C","criteria":["c"]}
        ]),
        vec![],
        vec![],
    )
    .await;
    let (_tkt2, jobs2) = create_ticket(
        &store,
        &task,
        WORKER_A,
        "Second Ticket",
        json!([{"title":"Next Job","criteria":["n"]}]),
        vec![&tkt1],
        vec![],
    )
    .await;

    // 1. off mode -> work done outputs only the single completed line
    set_job_status(&store, WORKER_A, &jobs1[0], "doing", json!({})).await;
    let out_off = run_cli(
        profile.path(),
        &[
            "work",
            "done",
            &jobs1[0],
            "--actor",
            WORKER_A,
            "--result",
            "a done",
        ],
    );
    assert!(out_off.status.success());
    let text_off = String::from_utf8(out_off.stdout).unwrap();
    assert_eq!(text_off.lines().count(), 1);
    assert!(!text_off.contains("新規セッション"));

    // 2. job mode -> completing Job B proposes Job C in same Ticket
    assert!(run_cli(profile.path(), &["work", "context-mode", "job"]).status.success());
    set_job_status(&store, WORKER_A, &jobs1[1], "doing", json!({})).await;
    let out_job = run_cli(
        profile.path(),
        &[
            "work",
            "done",
            &jobs1[1],
            "--actor",
            WORKER_A,
            "--result",
            "b done",
        ],
    );
    assert!(out_job.status.success());
    let text_job = String::from_utf8(out_job.stdout).unwrap();
    assert!(text_job.contains("Jobが完了しました。"));
    assert!(text_job.contains(&format!("Job: {}", jobs1[2])));
    assert!(text_job.contains(&format!("work brief {}", jobs1[2])));

    // 3. ticket mode -> completing final Job C proposes Second Ticket (and includes JSON field)
    assert!(run_cli(profile.path(), &["work", "context-mode", "ticket"]).status.success());
    set_job_status(&store, WORKER_A, &jobs1[2], "doing", json!({})).await;
    let out_ticket_json = run_cli(
        profile.path(),
        &[
            "work",
            "done",
            &jobs1[2],
            "--actor",
            WORKER_A,
            "--result",
            "c done",
            "--json",
        ],
    );
    assert!(out_ticket_json.status.success());
    let parsed: Value = serde_json::from_slice(&out_ticket_json.stdout).unwrap();
    assert_eq!(parsed["context_transition"]["should_propose"], true);
    assert_eq!(parsed["context_transition"]["boundary"], "ticket");
    assert_eq!(parsed["context_transition"]["next"]["job_id"], jobs2[0]);

    let _ = ipc::stop(profile.path()).await;
    let _ = handle.await;
}
