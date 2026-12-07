use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::Duration,
};

struct Profile(PathBuf);
impl Profile {
    fn command(&self, args: &[&str]) -> Output {
        eprintln!("Starting CLI {}", args[0]);
        let output = Command::new(env!("CARGO_BIN_EXE_ttjcore"))
            .arg("--home")
            .arg(&self.0)
            .args(args)
            .env_remove("TTJCORE_DATABASE_URL")
            .output()
            .unwrap();
        eprintln!("CLI {} exited", args[0]);
        output
    }
}

fn ipc_temp_root() -> PathBuf {
    #[cfg(unix)]
    {
        PathBuf::from("/tmp")
    }
    #[cfg(windows)]
    {
        std::env::temp_dir()
    }
}

#[test]
fn watch_streams_job_state_and_exits_only_when_ticket_is_terminal() {
    let temp_root = ipc_temp_root();
    let profile = Profile(temp_root.join(format!("ttj-watch-{}", uuid::Uuid::new_v4())));
    assert!(profile.command(&["ensure"]).status.success());
    let call = |method: &str, params: Value| {
        let output = profile.command(&["call", method, "--params", &params.to_string()]);
        assert!(
            output.status.success(),
            "{method}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let result = serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone();
        result.get("value").unwrap_or(&result).clone()
    };
    call(
        "document.import",
        serde_json::json!({"actor":["owner"],"reason":"Watch test","documents":[{
            "protocol":ttjcore::PROTOCOL_VERSION,
            "workers":[{"id":"wkr-abcdef001","name":"Watcher"}],

            "project":{"id":"pj-abcdef-1","name":"Watch",
                "knowledges":[{"id":"knw-abcdef-1","content":"First context"},{"id":"knw-abcdef-2","content":"Second context"},{"id":"knw-abcdef-3","content":"Stored Task context"}],
                "tasks":[{"id":"tsk-abcdef-1","title":"Watch state","criteria":["Verified"],"status":"doing","knowledges":["knw-abcdef-3"]}]},
            "tickets":[{"id":"tkt-abcdef-1","task":"tsk-abcdef-1","worker":"wkr-abcdef001","title":"Verify","status":"doing","knowledges":["knw-abcdef-1"],"handoff":{"content":"First handoff"},
                "jobs":[{"id":"job-abcdef-1","title":"Observe","criteria":["Verified"],"status":"doing","runs":[{"id":"run-abcdef-1","started":"2026-01-01T00:00:00Z"}]}]},
                {"id":"tkt-abcdef-2","task":"tsk-abcdef-1","worker":"wkr-abcdef001","title":"Other work","knowledges":["knw-abcdef-2"],"handoff":{"content":"Second handoff"},
                    "jobs":[{"id":"job-abcdef-2","title":"Other check","criteria":["Verified"]}]}]
        }]}),
    );
    let before = call("ticket.snapshot", serde_json::json!({"id":"tkt-abcdef-1"}));
    assert_eq!(
        before["context"],
        serde_json::json!(["First context", "First handoff"])
    );
    let other = call("ticket.snapshot", serde_json::json!({"id":"tkt-abcdef-2"}));
    assert_eq!(
        other["context"],
        serde_json::json!(["Second context", "Second handoff"])
    );
    let refused = profile.command(&["watch", "tkt-abcdef-1", "--osc7501"]);
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("requires a terminal"));
    assert_eq!(
        before,
        call("ticket.snapshot", serde_json::json!({"id":"tkt-abcdef-1"}))
    );

    struct Watcher(std::process::Child);
    impl Drop for Watcher {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut watcher = Watcher(
        Command::new(env!("CARGO_BIN_EXE_ttjcore"))
            .arg("--home")
            .arg(&profile.0)
            .args(["watch", "tkt-abcdef-1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = watcher.0.stdout.take().unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if sender.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let next = || {
        let line = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("watch did not publish");
        assert!(!line.contains('\u{1b}'));
        serde_json::from_str::<Value>(&line).unwrap()
    };
    assert_eq!(next(), before);
    call(
        "status.set",
        serde_json::json!({"actor":["wkr-abcdef001"],"reason":"External result pending","id":"job-abcdef-1","revision":before["job"]["revision"],"status":"waiting"}),
    );
    let updated = next();
    assert_eq!(updated["job"]["record"]["status"], "waiting");
    assert!(updated["cursor"].as_i64().unwrap() > before["cursor"].as_i64().unwrap());
    call(
        "run.finish",
        serde_json::json!({"actor":["wkr-abcdef001"],"reason":"Attempt ended","id":"run-abcdef-1","revision":updated["run"]["revision"],"result":"succeeded"}),
    );
    let ended = next();
    assert_eq!(ended["run"]["active"], false);
    assert_eq!(ended["ticket"]["record"]["status"], "waiting");
    assert!(watcher.0.try_wait().unwrap().is_none());
    call(
        "status.set",
        serde_json::json!({"actor":["wkr-abcdef001"],"reason":"Verified completion","id":"job-abcdef-1","revision":ended["job"]["revision"],"status":"completed","resolved":true,"criteria_met":true,"result":"Observed state"}),
    );
    assert_eq!(next()["ticket"]["record"]["status"], "completed");
    for _ in 0..100 {
        if watcher.0.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        watcher
            .0
            .try_wait()
            .unwrap()
            .expect("watch did not exit")
            .success()
    );
    reader.join().unwrap();
}
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = self.command(&["stop"]);
        for _ in 0..100 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn ensure_initializes_once_and_survives_the_launching_cli() {
    let temp_root = ipc_temp_root();
    let profile = Profile(temp_root.join(format!("ttjcore-startup-{}", uuid::Uuid::new_v4())));
    std::thread::scope(|scope| {
        let first = scope.spawn(|| profile.command(&["ensure"]));
        let second = scope.spawn(|| profile.command(&["ensure"]));
        for result in [first.join().unwrap(), second.join().unwrap()] {
            assert!(result.status.success(), "ensure failed");
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap()["ready"],
                true
            );
        }
    });
    let created = profile.command(&[
        "call",
        "project.create",
        "--params",
        r#"{"actor":["operator"],"reason":"Startup contract","record":{"name":"Startup"}}"#,
    ]);
    assert!(created.status.success());
    let list = profile.command(&["call", "project.list"]);
    assert!(list.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap()["result"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(profile.command(&["stop"]).status.success());
}

#[test]
fn installed_profiles_keep_their_own_settings_and_core_lifecycle() {
    let temp_root = ipc_temp_root();
    let install = Profile(temp_root.join(format!("ttj install #% {}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&install.0).unwrap();
    let source = PathBuf::from(env!("CARGO_BIN_EXE_ttjcore"));
    let exe = install.0.join(source.file_name().unwrap());
    std::fs::copy(source, &exe).unwrap();
    let first = Profile(install.0.join("profiles").join("first"));
    let second = Profile(install.0.join("profiles").join("second"));
    for profile in [&first, &second] {
        std::fs::create_dir_all(&profile.0).unwrap();
        std::fs::write(profile.0.join("config.json"), "{}").unwrap();
    }
    let run = |profile: &str, args: &[&str]| {
        Command::new(&exe)
            .args(["--profile", profile])
            .args(args)
            .env("TTJCORE_HOME", install.0.join("unused"))
            .env("TTJCORE_DATABASE_URL", "unused-invalid-url")
            .output()
            .unwrap()
    };
    let success = |profile: &str, args: &[&str]| {
        let result = run(profile, args);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        result
    };
    success("first", &["ensure", "--saved"]);
    success("second", &["ensure", "--saved"]);
    success(
        "first",
        &[
            "call",
            "project.create",
            "--params",
            r#"{"actor":["operator"],"reason":"Profile isolation","record":{"name":"Only in first"}}"#,
        ],
    );
    let count = |profile| {
        let output = success(profile, &["call", "project.list"]);
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"]["items"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!((count("first"), count("second")), (1, 0));
    assert!(first.0.join("core.sqlite").is_file());
    assert!(second.0.join("core.sqlite").is_file());
    assert!(!install.0.join("unused").exists());

    let config = first.0.join("config.json");
    std::fs::write(&config, r#"{"sqlite_file":"next %.sqlite"}"#).unwrap();
    let mismatch = run("first", &["ensure"]);
    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("uses different"));
    assert!(!first.0.join("next %.sqlite").exists());
    assert_eq!(count("first"), 1);
    std::fs::write(&config, "invalid").unwrap();
    success("first", &["stop"]);
    assert!(!run("first", &["call", "project.list"]).status.success());
    assert_eq!(count("second"), 0);
    assert!(!run("first", &["ensure"]).status.success());
    std::fs::write(&config, r#"{"sqlite_file":"next %.sqlite"}"#).unwrap();
    let restarted = success("first", &["ensure"]);
    assert!(restarted.stderr.is_empty());
    assert_eq!(count("first"), 0);
    assert!(first.0.join("next %.sqlite").is_file());
    success("first", &["stop"]);
    success("second", &["stop"]);
}

#[test]
fn cli_imports_and_exports_combined_and_split_ttj_files() {
    let temp_root = ipc_temp_root();
    let first = Profile(temp_root.join(format!("ttj-files-a-{}", uuid::Uuid::new_v4())));
    let second = Profile(temp_root.join(format!("ttj-files-b-{}", uuid::Uuid::new_v4())));
    assert!(first.command(&["ensure"]).status.success());
    assert!(second.command(&["ensure"]).status.success());
    let document = ttjcore::document::Document::parse(&serde_json::json!({
        "protocol":ttjcore::PROTOCOL_VERSION,
        "workers":[{"id":"wkr-abcdef001","name":"Operator"}],

        "project":{"id":"pj-abcdef-1","name":"CLI files","knowledges":[{"id":"knw-abcdef-4","content":"File context. Reason: verified requirement."}],"tasks":[{"id":"tsk-abcdef-1","title":"Deliver","criteria":["Verified"]}]},
        "tickets":[{"id":"tkt-abcdef-1","task":"tsk-abcdef-1","worker":"wkr-abcdef001","title":"Prepare","knowledges":["knw-abcdef-4"],"exclusions":["Publish"],"handoff":{"content":"Check publication"},"jobs":[{"id":"job-abcdef-1","title":"Draft","criteria":["Checked"]}]}]
    })).unwrap();
    let source = first.0.join("source.json");
    document.write(&source).unwrap();
    let imported = first.command(&[
        "import",
        "--file",
        source.to_str().unwrap(),
        "--actor",
        r#"["owner"]"#,
        "--reason",
        "Verified import",
    ]);
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let combined = first.0.join("combined.json");
    assert!(
        first
            .command(&[
                "export",
                "pj-abcdef-1",
                "--file",
                combined.to_str().unwrap()
            ])
            .status
            .success()
    );
    assert_eq!(
        ttjcore::document::Document::read(&combined).unwrap(),
        document
    );
    let split = first.0.join("split");
    assert!(
        first
            .command(&[
                "export",
                "pj-abcdef-1",
                "--directory",
                split.to_str().unwrap()
            ])
            .status
            .success()
    );
    let project_file = split.join("project.json");
    let ticket_file = split.join("tickets/tkt-abcdef-1.json");
    assert!(
        second
            .command(&[
                "import",
                "--file",
                project_file.to_str().unwrap(),
                "--file",
                ticket_file.to_str().unwrap(),
                "--actor",
                r#"["owner"]"#,
                "--reason",
                "Verified split import"
            ])
            .status
            .success()
    );
    let exported = second.0.join("exported.json");
    assert!(
        second
            .command(&[
                "export",
                "pj-abcdef-1",
                "--file",
                exported.to_str().unwrap()
            ])
            .status
            .success()
    );
    assert_eq!(
        ttjcore::document::Document::read(exported).unwrap(),
        document
    );
    let call = |method: &str, params: Value| {
        let output = first.command(&["call", method, "--params", &params.to_string()]);
        assert!(
            output.status.success(),
            "{method}: {} {}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone()
    };
    let job = call("job.get", serde_json::json!({"id":"job-abcdef-1"}));
    let run = call(
        "run.start",
        serde_json::json!({"actor":["wkr-abcdef001"],"reason":"Check export guards","job":"job-abcdef-1","revision":job["revision"]}),
    );
    for (status, release) in [("paused", false), ("doing", true)] {
        let task = call("task.get", serde_json::json!({"id":"tsk-abcdef-1"}));
        call(
            "status.set",
            serde_json::json!({"id":"tsk-abcdef-1","revision":task["revision"],"status":status,"release":release,"actor":["owner"],"reason":"Verify stop before export"}),
        );
    }
    let before = call("project.snapshot", serde_json::json!({"id":"pj-abcdef-1"}));
    let refused_file = first.0.join("refused.json");
    let refused_directory = first.0.join("refused-split");
    std::fs::write(&refused_file, b"existing output").unwrap();
    for (option, path) in [
        ("--file", &refused_file),
        ("--directory", &refused_directory),
    ] {
        let output = first.command(&["export", "pj-abcdef-1", option, path.to_str().unwrap()]);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("without losing its execution or resume guards")
        );
        assert_eq!(
            before,
            call("project.snapshot", serde_json::json!({"id":"pj-abcdef-1"}))
        );
    }
    assert_eq!(std::fs::read(&refused_file).unwrap(), b"existing output");
    assert!(!refused_directory.exists());
    let run = call(
        "run.get",
        serde_json::json!({"id":run["value"]["run"]["record"]["id"]}),
    );
    call(
        "run.finish",
        serde_json::json!({"id":run["record"]["id"],"revision":run["revision"],"actor":["wkr-abcdef001"],"reason":"Confirmed process stopped","result":"interrupted"}),
    );
    for (option, path) in [
        ("--file", &refused_file),
        ("--directory", &refused_directory),
    ] {
        assert!(
            first
                .command(&["export", "pj-abcdef-1", option, path.to_str().unwrap()])
                .status
                .success()
        );
    }
    assert_eq!(
        ttjcore::document::Document::read(&refused_file)
            .unwrap()
            .tickets[0]
            .jobs[0]
            .runs[0]
            .result
            .as_deref(),
        Some("interrupted")
    );
}

#[tokio::test]
async fn migrate_upgrades_existing_work_and_preserves_project_assets() {
    use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
    use serde_json::json;
    use ttjcore::{
        document::Document,
        entity::{meta, record},
        store::Store,
    };

    let profile = Profile(ipc_temp_root().join(format!("ttj-migrate-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&profile.0).unwrap();
    let path = profile.0.join("core.sqlite");
    let url = format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    );
    let store = Store::connect(&url, true).await.unwrap();
    let project = "pj-abcdef-1";
    let task = "tsk-abcdef-1";
    let ticket = "tkt-abcdef-1";
    let job = "job-abcdef-1";
    let run = "run-abcdef-1";
    let worker = "wkr-abcdef-1";
    let finding = "fnd-abcdef-1";
    for (id, kind, parent, body) in [
        (
            project,
            "project",
            None,
            json!({"id":project,"name":"Previous project"}),
        ),
        (worker, "worker", None, json!({"id":worker,"name":"Worker"})),
        (
            "previous-rule",
            "knowledge",
            Some(project),
            json!({"id":"previous-rule","content":"Keep this","status":"active"}),
        ),
        (
            task,
            "task",
            Some(project),
            json!({"id":task,"title":"Deliver","status":"doing","criteria":["Checked"],"handoff":{"target_ticket_id":ticket,"context":"Review first"}}),
        ),
        (
            ticket,
            "ticket",
            Some(task),
            json!({"id":ticket,"task_id":task,"worker_id":worker,"title":"Review","status":"waiting","knowledges":["previous-rule"],"scope_paths":["src"]}),
        ),
        (
            job,
            "job",
            Some(ticket),
            json!({"id":job,"title":"Verify","criteria":["Checked"],"status":"waiting","run":true,"artifacts":["report.txt"]}),
        ),
        (
            run,
            "run",
            Some(job),
            json!({"id":run,"started":"2026-01-01T00:00:00Z","wait":{"target":"review","resume_point":"Verify the report","watch":{"kind":"shell","target":"review","dedup_key":"approval"}}}),
        ),
        (
            finding,
            "finding",
            Some(project),
            json!({"id":finding,"project":project,"kind":"issue","summary":"Follow up","status":"open","source_ticket_id":ticket,"last_seen_ticket_id":ticket,"seen_count":2}),
        ),
    ] {
        let mut flags = json!({});
        if kind == "job" {
            flags["waiting"] = json!(true);
        }
        record::ActiveModel {
            id: Set(id.into()),
            kind: Set(kind.into()),
            parent: Set(parent.map(str::to_owned)),
            body: Set(body),
            revision: Set(5),
            started: Set(matches!(kind, "task" | "ticket" | "job" | "run")),
            deleted: Set(false),
            active: Set(kind == "run"),
            flags: Set(flags),
        }
        .insert(&store.db)
        .await
        .unwrap();
    }
    meta::ActiveModel {
        id: Set(1),
        protocol: Set("TTJ/1.2.0".into()),
    }
    .update(&store.db)
    .await
    .unwrap();
    store.db.close().await.unwrap();
    assert!(Store::connect(&url, false).await.is_err());

    let cli = profile.command(&["migrate"]);
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let migrated: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(migrated["protocol"], ttjcore::PROTOCOL_VERSION);
    assert_eq!(migrated["migrated"], true);
    let store = Store::connect(&url, false).await.unwrap();
    let result = store
        .call("document.export", json!({"project":project}))
        .await
        .unwrap();
    Document::parse(&result).unwrap();
    let work = &result["tickets"][0];
    assert_ne!(work["worker"], worker);
    assert_eq!(work["worker"], result["workers"][0]["id"]);
    assert_eq!(
        work["knowledges"][0],
        result["project"]["knowledges"][0]["id"]
    );
    assert_eq!(work["handoff"]["content"], "Review first");
    assert_eq!(work["jobs"][0]["resume"], "Verify the report");
    assert_eq!(
        work["jobs"][0]["runs"][0]["wait"]["watch"]["key"],
        "approval"
    );
    let artifact = &result["project"]["artifacts"][0];
    assert_eq!(work["jobs"][0]["evidence"][0], artifact["id"]);
    assert_eq!(artifact["uri"], "report.txt");
    assert_eq!(result["project"]["findings"][0]["tickets"], json!([ticket]));
    assert_eq!(result["project"]["findings"][0]["count"], 2);
    assert_eq!(
        record::Entity::find_by_id(ticket)
            .one(&store.db)
            .await
            .unwrap()
            .unwrap()
            .revision,
        5
    );
    store.db.close().await.unwrap();

    let repeated = profile.command(&["migrate"]);
    assert!(repeated.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&repeated.stdout).unwrap()["migrated"],
        false
    );
}

#[tokio::test]
async fn migrate_removes_legacy_session_records_and_keeps_session_history() {
    use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
    use serde_json::json;
    use ttjcore::{
        entity::{history, meta, record},
        store::Store,
    };

    let profile =
        Profile(ipc_temp_root().join(format!("ttj-migrate-session-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&profile.0).unwrap();
    let path = profile.0.join("core.sqlite");
    let url = format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    );
    let store = Store::connect(&url, true).await.unwrap();
    let project = "pj-abcdef-1";
    let worker = "wkr-abcdef001";
    let session = "ssn-3askdbpf-1";
    for (id, kind, parent, deleted, body) in [
        (
            project,
            "project",
            None,
            false,
            json!({"id":project,"name":"Legacy project"}),
        ),
        (
            worker,
            "worker",
            None,
            false,
            json!({"id":worker,"name":"Worker"}),
        ),
        (
            session,
            "session",
            Some(worker),
            true,
            json!({"id":session,"started":"2026-11-27T05:55:25Z","worker_id":worker}),
        ),
    ] {
        record::ActiveModel {
            id: Set(id.into()),
            kind: Set(kind.into()),
            parent: Set(parent.map(str::to_owned)),
            body: Set(body),
            revision: Set(1),
            started: Set(false),
            deleted: Set(deleted),
            active: Set(false),
            flags: Set(json!({})),
        }
        .insert(&store.db)
        .await
        .unwrap();
    }
    history::ActiveModel {
        operation: Set("op-session-1".into()),
        project: Set(project.into()),
        target: Set(session.into()),
        event: Set("session.create".into()),
        actor: Set(json!([session])),
        timestamp: Set("2026-11-27T05:55:25Z".into()),
        reason: Set("Legacy session".into()),
        revision: Set(1),
        before: Set(None),
        after: Set(Some(json!({
            "kind": "session",
            "record": {"id": session, "started": "2026-11-27T05:55:25Z", "worker_id": worker},
            "revision": 1,
            "deleted": false
        }))),
        ..Default::default()
    }
    .insert(&store.db)
    .await
    .unwrap();
    meta::ActiveModel {
        id: Set(1),
        protocol: Set("TTJ/1.2.0".into()),
    }
    .update(&store.db)
    .await
    .unwrap();
    store.db.close().await.unwrap();

    let cli = profile.command(&["migrate"]);
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    let migrated: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(migrated["migrated"], true);
    assert_eq!(migrated["protocol"], ttjcore::PROTOCOL_VERSION);

    let store = Store::connect(&url, false).await.unwrap();
    assert!(
        record::Entity::find_by_id(session)
            .one(&store.db)
            .await
            .unwrap()
            .is_none()
    );
    let timeline = store
        .call("timeline.list", json!({"project": project}))
        .await
        .unwrap();
    assert_eq!(timeline[0]["target"], session);
    assert_eq!(timeline[0]["kind"], "session");
    assert_eq!(timeline[0]["actor"], json!([session]));
    store.db.close().await.unwrap();
}

#[tokio::test]
async fn failed_migrate_reports_kind_and_rolls_back_without_leaving_sqlite_journal() {
    use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
    use serde_json::json;
    use ttjcore::{
        entity::{meta, record},
        store::Store,
    };

    let profile =
        Profile(ipc_temp_root().join(format!("ttj-migrate-fail-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&profile.0).unwrap();
    let path = profile.0.join("core.sqlite");
    let url = format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    );
    let store = Store::connect(&url, true).await.unwrap();
    record::ActiveModel {
        id: Set("unk-abcdef-1".into()),
        kind: Set("mystery".into()),
        parent: Set(None),
        body: Set(json!({"id":"unk-abcdef-1"})),
        revision: Set(1),
        started: Set(false),
        deleted: Set(false),
        active: Set(false),
        flags: Set(json!({})),
    }
    .insert(&store.db)
    .await
    .unwrap();
    meta::ActiveModel {
        id: Set(1),
        protocol: Set("TTJ/1.2.0".into()),
    }
    .update(&store.db)
    .await
    .unwrap();
    store.db.close().await.unwrap();

    let cli = profile.command(&["migrate"]);
    assert!(!cli.status.success());
    assert!(cli.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&cli.stderr);
    assert!(stderr.contains("unk-abcdef-1"), "{stderr}");
    assert!(stderr.contains("kind 'mystery'"), "{stderr}");
    assert!(stderr.contains("Unknown record kind"), "{stderr}");
    assert!(stderr.contains("ttj_records"), "{stderr}");
    assert!(
        !profile.0.join("core.sqlite-journal").exists(),
        "core.sqlite-journal must be cleaned up on rollback"
    );

    let db = sea_orm::Database::connect(&url).await.unwrap();
    let current = meta::Entity::find_by_id(1).one(&db).await.unwrap().unwrap();
    assert_eq!(current.protocol, "TTJ/1.2.0");
    db.close().await.unwrap();
}

#[test]
fn ensure_respects_no_autostart_hold_file_and_env_var() {
    let profile =
        Profile(ipc_temp_root().join(format!("ttj-no-autostart-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir_all(&profile.0).unwrap();

    let blocked_by_env = Command::new(env!("CARGO_BIN_EXE_ttjcore"))
        .arg("--home")
        .arg(&profile.0)
        .arg("ensure")
        .env_remove("TTJCORE_DATABASE_URL")
        .env("TTJCORE_NO_AUTOSTART", "1")
        .output()
        .unwrap();
    assert!(!blocked_by_env.status.success());
    assert!(String::from_utf8_lossy(&blocked_by_env.stderr).contains("TTJCORE_NO_AUTOSTART"));
    assert!(!profile.0.join("connection.json").exists());

    let hold = profile.0.join("no-autostart");
    std::fs::write(&hold, "migration in progress\n").unwrap();
    let blocked_by_file = profile.command(&["ensure"]);
    assert!(!blocked_by_file.status.success());
    assert!(String::from_utf8_lossy(&blocked_by_file.stderr).contains("no-autostart"));
    assert!(!profile.0.join("connection.json").exists());

    std::fs::remove_file(&hold).unwrap();
    let started = profile.command(&["ensure"]);
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    assert!(profile.command(&["stop"]).status.success());
}
