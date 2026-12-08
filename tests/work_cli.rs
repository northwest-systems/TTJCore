use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
    time::Duration,
};
use ttjcore::{PROTOCOL_VERSION, ipc, store::Store};

const PROJECT: &str = "pj-abcdef-1";
const WORKER: &str = "wkr-abcdef001";

#[test]
fn work_subcommands_show_help_and_guide_unknown_options_without_ipc() {
    for (subcommand, id, syntax) in [
        ("quick-start", None, "--project ID --worker ID --title TEXT"),
        ("brief", Some("job-test-1"), "TICKET-OR-JOB"),
        ("start", Some("job-test-1"), "TICKET-OR-JOB --actor ID"),
        ("done", Some("job-test-1"), "JOB --actor ID --result TEXT"),
        (
            "block",
            Some("job-test-1"),
            "TICKET-OR-JOB --actor ID (--kind | --category | --block) KIND --reason TEXT",
        ),
        ("list", None, "[--project ID] [--active]"),
        ("projects", None, "[--json]"),
        ("workers", None, "[--json]"),
    ] {
        let invoke = |arguments: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_ttjcore"))
                .args(["work", subcommand])
                .args(arguments)
                .output()
                .unwrap()
        };
        let usage = format!("Usage: ttjcore work {subcommand} {syntax}");
        for flag in ["--help", "-h"] {
            let output = invoke(&[flag]);
            assert!(output.status.success(), "{subcommand} {flag}");
            assert!(output.stderr.is_empty());
            let help = String::from_utf8(output.stdout).unwrap();
            assert!(help.starts_with(&usage));
            if subcommand == "quick-start" {
                assert!(help.contains("--job") && help.contains("--path"));
            }
        }
        for id in std::iter::once(None).chain(id.map(Some)) {
            let mut arguments: Vec<_> = id.into_iter().collect();
            arguments.push("--typo");
            let output = invoke(&arguments);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.starts_with("Unknown option --typo\n"));
            assert!(error.lines().nth(1).unwrap().starts_with(&usage));
            assert_eq!(error.lines().count(), 2);
        }
    }
}

#[test]
fn nested_work_and_registry_commands_show_help_without_ipc() {
    for words in [
        "work",
        "work board",
        "work wait",
        "work handoff",
        "work handoff set",
        "work handoff clear",
        "work finding",
        "work finding report",
        "work finding list",
        "work finding get",
        "work finding triage",
        "work artifact",
        "work artifact create",
        "work artifact get",
        "work artifact list",
        "work artifact update",
        "work watch",
        "work watch upsert",
        "work watch list",
        "work watch clear",
        "finding report",
        "finding list",
        "icons list",
        "watch list",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ttjcore"))
            .args(words.split_ascii_whitespace())
            .arg("--help")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{words}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let help = String::from_utf8_lossy(&output.stdout);
        assert!(help.starts_with(&format!("Usage: ttjcore {words}")));
        if words == "work" {
            assert!(help.contains("projects|workers"));
        }
    }
}

async fn fixture() -> Store {
    let store = Store::connect("sqlite::memory:", true).await.unwrap();
    for (method, id, name) in [
        ("project.create", PROJECT, "Demo project"),
        ("worker.create", WORKER, "Assigned worker"),
    ] {
        store
            .call(
                method,
                json!({"actor":["operator"],"record":{"id":id,"name":name}}),
            )
            .await
            .unwrap();
    }
    store
}

#[tokio::test]
async fn project_list_summary_omits_child_records_and_default_is_full() {
    let store = fixture().await;
    for (method, record) in [
        (
            "knowledge.create",
            json!({"content":"Full Knowledge content"}),
        ),
        (
            "artifact.create",
            json!({"title":"Report","kind":"file","uri":"report.txt","summary":"Full Artifact content"}),
        ),
    ] {
        store
            .call(
                method,
                json!({"actor":["operator"],"parent":PROJECT,"record":record}),
            )
            .await
            .unwrap();
    }
    let full = store.call("project.list", json!({})).await.unwrap();
    assert_eq!(
        full,
        store
            .call("project.list", json!({"summary":false}))
            .await
            .unwrap()
    );
    let record = &full["items"][0]["record"];
    assert_eq!(record["knowledges"][0]["content"], "Full Knowledge content");
    assert_eq!(record["artifacts"][0]["summary"], "Full Artifact content");

    let compact = store
        .call("project.list", json!({"summary":true}))
        .await
        .unwrap();
    let mut expected = full;
    expected["items"][0]["record"] = json!({"id":PROJECT,"name":"Demo project"});
    assert_eq!(compact, expected);
}

struct WorkServer {
    home: PathBuf,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Drop for WorkServer {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl WorkServer {
    async fn start(store: Arc<Store>) -> Self {
        // Keep the IPC path short enough for Unix domain sockets.
        #[cfg(unix)]
        let root = PathBuf::from("/tmp");
        #[cfg(windows)]
        let root = std::env::temp_dir();
        let home = root.join(format!("ttjcore-work-{}", uuid::Uuid::new_v4()));
        let task = tokio::spawn(ipc::serve(store, home.clone()));
        tokio::time::timeout(Duration::from_secs(5), async {
            while !home.join("connection.json").exists() {
                assert!(
                    !task.is_finished(),
                    "IPC server exited before publishing its endpoint"
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        Self { home, task }
    }

    fn work(&self, args: &[&str]) -> Output {
        invoke(Some(&self.home), "work", args)
    }

    async fn stop(mut self) {
        ipc::stop(&self.home).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), &mut self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

fn invoke(home: Option<&Path>, command: &str, args: &[&str]) -> Output {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_ttjcore"));
    if let Some(home) = home {
        cli.arg("--home").arg(home);
    }
    cli.arg(command).args(args).output().unwrap()
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

fn json_output(output: Output) -> Value {
    serde_json::from_str(&stdout(output)).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_projects_and_workers_print_ids_and_names_or_json() {
    let store = Arc::new(fixture().await);
    store.call("knowledge.create", json!({
        "actor":["operator"],"parent":PROJECT,"record":{"content":"Unneeded Project context"}
    })).await.unwrap();
    let server = WorkServer::start(store.clone()).await;
    for (cmd, id, name, method, params) in [
        (
            "projects",
            PROJECT,
            "Demo project",
            "project.list",
            json!({"summary":true}),
        ),
        (
            "workers",
            WORKER,
            "Assigned worker",
            "worker.list",
            json!({}),
        ),
    ] {
        assert_eq!(
            stdout(server.work(&[cmd])).lines().collect::<Vec<_>>(),
            [format!("{id} {name}")]
        );
        assert_eq!(
            json_output(server.work(&[cmd, "--json"])),
            store.call(method, params).await.unwrap()
        );
    }
    server.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quick_start_creates_three_ordered_jobs_and_starts_the_first() {
    let store = Arc::new(fixture().await);
    let server = WorkServer::start(store.clone()).await;
    let args = [
        "quick-start",
        "--project",
        PROJECT,
        "--worker",
        WORKER,
        "--title",
        "Three steps",
        "--criteria",
        "All steps verified",
    ];
    let invalid = server.work(&[args.as_slice(), &["--job", " :: criterion"]].concat());
    assert_eq!(invalid.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("--job requires a non-empty title"));
    assert_eq!(
        store.call("task.list", json!({})).await.unwrap()["items"],
        json!([])
    );

    let brief = json_output(
        server.work(
            &[
                args.as_slice(),
                &[
                    "--job",
                    " First :: criteria1 :: :: criteria2 ",
                    "--job",
                    "Second",
                    "--job",
                    "Third:: ",
                    "--path",
                    "src/work_cli.rs",
                    "--path",
                    "tests/work_cli.rs",
                    "--exclusion",
                    "Keep existing behavior",
                    "--permission",
                    "Edit CLI",
                    "--noask",
                    "--json",
                ],
            ]
            .concat(),
        ),
    );
    let task = &brief["task"]["record"];
    let ticket_id = &brief["ticket"]["record"]["id"];
    let ticket = store
        .call("ticket.get", json!({"id":ticket_id}))
        .await
        .unwrap();
    let ticket = &ticket["record"];
    let jobs = ticket["jobs"].as_array().unwrap();
    assert_eq!(brief["project"], PROJECT);
    assert_eq!(task["title"], "Three steps");
    assert_eq!(task["criteria"], json!(["All steps verified"]));
    assert_eq!(ticket["task"], task["id"]);
    assert_eq!(ticket["worker"], WORKER);
    assert_eq!(
        ticket["paths"],
        json!(["src/work_cli.rs", "tests/work_cli.rs"])
    );
    assert_eq!(ticket["exclusions"], json!(["Keep existing behavior"]));
    assert_eq!(ticket["permissions"], json!(["Edit CLI"]));
    assert_eq!(ticket["noask"], true);
    assert_eq!(jobs.len(), 3);
    for (job, title, criteria, status) in [
        (
            &jobs[0],
            "First",
            json!(["criteria1", "criteria2"]),
            "doing",
        ),
        (&jobs[1], "Second", json!(["Second"]), "todo"),
        (&jobs[2], "Third", json!(["Third"]), "todo"),
    ] {
        assert_eq!(job["title"], title);
        assert_eq!(job["criteria"], criteria);
        assert_eq!(job["status"], status);
    }
    assert_eq!(brief["job"]["record"]["id"], jobs[0]["id"]);
    assert_eq!(brief["job"]["record"]["status"], "doing");
    assert_eq!(
        store.call("task.list", json!({})).await.unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store.call("ticket.list", json!({})).await.unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    server.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quick_start_keeps_single_job_behavior_with_or_without_paths() {
    let server = WorkServer::start(Arc::new(fixture().await)).await;
    let args = [
        "quick-start",
        "--project",
        PROJECT,
        "--worker",
        WORKER,
        "--title",
        "One step",
        "--criteria",
        "Verified",
        "--criteria",
        "Recorded",
    ];
    for (options, paths) in [
        (&["--json"][..], Value::Null),
        (
            &["--json", "--path", "src/main.rs"][..],
            json!(["src/main.rs"]),
        ),
    ] {
        let brief = json_output(server.work(&[args.as_slice(), options].concat()));
        let ticket = &brief["ticket"]["record"];
        let job = &brief["job"]["record"];
        assert_eq!(ticket["jobs"].as_array().unwrap().len(), 1);
        assert_eq!(ticket["paths"], paths);
        assert_eq!(job["title"], "One step");
        assert_eq!(job["status"], "doing");
        assert_eq!(job["criteria"], json!(["Verified", "Recorded"]));
        assert_eq!(job["criteria"], brief["task"]["record"]["criteria"]);
    }
    let compact = stdout(server.work(&args));
    assert!(compact.lines().any(|line| line == "job criteria Verified"));
    server.stop().await;
}

#[test]
fn methods_supports_full_discovery_names_prefix_and_exact_match() {
    let discovery = ttjcore::store::discover();
    let methods = discovery["methods"].as_array().unwrap();
    let run = |args| json_output(invoke(None, "methods", args));
    assert_eq!(
        run(&[]),
        json!({"protocol":PROTOCOL_VERSION,"result":discovery})
    );
    let names: Vec<_> = methods.iter().map(|method| &method["name"]).collect();
    assert_eq!(
        run(&["--names"]),
        json!({"protocol":PROTOCOL_VERSION,"methods":names})
    );
    let tickets: Vec<_> = methods
        .iter()
        .filter(|method| method["name"].as_str().unwrap().starts_with("ticket."))
        .collect();
    assert!(!tickets.is_empty());
    assert_eq!(
        run(&["ticket."]),
        json!({"protocol":PROTOCOL_VERSION,"result":{"methods":tickets}})
    );
    let exact = run(&["task.create"]);
    assert_eq!(exact["result"]["methods"].as_array().unwrap().len(), 1);
    assert_eq!(exact["result"]["methods"][0]["name"], "task.create");
    assert_eq!(run(&["no.such.method"])["result"]["methods"], json!([]));
}
