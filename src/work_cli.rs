use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
use ttjcore::{
    PROTOCOL_VERSION,
    context::{self, ContextMode},
    ipc,
};

type CliResult<T> = Result<T, String>;

struct Options<'a> {
    id: Option<&'a str>,
    values: BTreeMap<&'a str, Vec<&'a str>>,
}

impl<'a> Options<'a> {
    fn parse(
        args: &'a [String],
        positional: bool,
        flags: &[&str],
        single: &[&str],
        repeated: &[&str],
    ) -> CliResult<Self> {
        let mut args = args.iter().map(String::as_str);
        let id = if positional {
            let id = args.next().ok_or("Missing record ID")?;
            if id.starts_with('-') {
                return Err(format!("Unknown option {id}"));
            }
            Some(id)
        } else {
            None
        };
        let mut values = BTreeMap::<&str, Vec<&str>>::new();
        while let Some(key) = args.next() {
            if (flags.contains(&key) || single.contains(&key)) && values.contains_key(key) {
                return Err(format!("Repeated option {key}"));
            }
            let value = if flags.contains(&key) {
                ""
            } else if single.contains(&key) || repeated.contains(&key) {
                args.next()
                    .ok_or_else(|| format!("{key} requires a value"))?
            } else {
                return Err(format!("Unknown option {key}"));
            };
            values.entry(key).or_default().push(value);
        }
        Ok(Self { id, values })
    }

    fn has(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }

    fn all(&self, key: &str) -> &[&str] {
        self.values.get(key).map(Vec::as_slice).unwrap_or_default()
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.all(key).first().copied()
    }

    fn require(&self, key: &str) -> CliResult<&str> {
        self.get(key)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| format!("{key} is required"))
    }

    fn copy(&self, key: &str, params: &mut Value, field: &str) {
        if let Some(value) = self.get(key) {
            params[field] = json!(value);
        }
    }
}

async fn call(home: &Path, method: &str, params: Value) -> CliResult<Value> {
    let response = ipc::call(
        home,
        json!({
            "jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":method,"params":params
        }),
    )
    .await
    .map_err(|error| error.to_string())?;
    if let Some(error) = response.get("error") {
        return Err(error["message"]
            .as_str()
            .unwrap_or("Core RPC failed")
            .to_owned());
    }
    response
        .get("result")
        .cloned()
        .ok_or_else(|| "Missing Core RPC result".to_owned())
}

async fn brief(home: &Path, id: &str) -> CliResult<Value> {
    call(home, "ticket.brief", json!({"id":id})).await
}

async fn get(home: &Path, id: &str) -> CliResult<Value> {
    let kind = match id.split('-').next() {
        Some("tsk") => "task",
        Some("tkt") => "ticket",
        Some("job") => "job",
        Some("art") => "artifact",
        Some("fnd") => "finding",
        Some("run") => "run",
        _ => return Err("Use a Task, Ticket, Job, Artifact, Finding or Run ID".into()),
    };
    call(
        home,
        &format!("{kind}.get"),
        json!({"id":id,"summary":true}),
    )
    .await
}

async fn start_job(home: &Path, job: &Value, actor: &str) -> CliResult<Value> {
    let id = job["record"]["id"]
        .as_str()
        .ok_or("Ticket has no current Job")?;
    call(
        home,
        "status.set",
        json!({"actor":[actor],"id":id,"revision":job["revision"],"status":"doing"}),
    )
    .await?;
    brief(home, id).await
}

async fn quick_start(home: &Path, opts: &Options<'_>) -> CliResult<Value> {
    let worker = opts.require("--worker")?;
    let project = opts.require("--project")?;
    let title = opts.require("--title")?;
    let task_record = json!({"title":title,"criteria":opts.all("--criteria")});
    let paths = opts.all("--path");
    let specs = opts.all("--job");
    let exclusions = opts.all("--exclusion");
    let permissions = opts.all("--permission");
    let noask = opts.has("--noask");

    if specs.is_empty() && paths.is_empty() {
        let value = call(
            home,
            "task.create_one_shot",
            json!({
                "actor":[worker],"worker":worker,"parent":project,"record":task_record,
                "exclusions":exclusions,"permissions":permissions,"noask":noask,"start":true
            }),
        )
        .await?;
        let id = value["value"]["job"]["record"]["id"]
            .as_str()
            .ok_or("Missing new Job ID")?;
        return brief(home, id).await;
    }

    let jobs = if specs.is_empty() {
        vec![task_record.clone()]
    } else {
        specs
            .iter()
            .map(|spec| {
                let mut parts = spec.split("::").map(str::trim);
                let title = parts
                    .next()
                    .filter(|title| !title.is_empty())
                    .ok_or("--job requires a non-empty title")?;
                let mut criteria: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
                if criteria.is_empty() {
                    criteria.push(title);
                }
                let job = json!({"title":title,"criteria":criteria});
                ttjcore::engine::strings(&job, "criteria", true).map_err(|error| error.message)?;
                Ok(job)
            })
            .collect::<CliResult<Vec<_>>>()?
    };
    let mut ticket_record = json!({
        "worker":worker,"title":title,"jobs":jobs,"paths":paths,
        "exclusions":exclusions,"permissions":permissions,"noask":noask
    });
    for field in ["paths", "exclusions", "permissions"] {
        ttjcore::engine::strings(&ticket_record, field, false).map_err(|error| error.message)?;
    }
    call(home, "worker.get", json!({"id":worker})).await?;
    let task = call(
        home,
        "task.create",
        json!({"actor":[worker],"parent":project,"record":task_record}),
    )
    .await?;
    let task_id = task["value"]["record"]["id"]
        .as_str()
        .ok_or("Missing new Task ID")?;
    ticket_record["task"] = json!(task_id);
    let ticket = call(
        home,
        "ticket.create",
        json!({"actor":[worker],"record":ticket_record}),
    )
    .await
    .map_err(|error| format!("Could not create a Ticket for Task {task_id}. {error}"))?;
    let ticket = &ticket["value"]["record"];
    let id = ticket["jobs"][0]["id"]
        .as_str()
        .ok_or("Missing new Job ID")?;
    let started = async {
        let job = get(home, id).await?;
        start_job(home, &job, worker).await
    }
    .await;
    started.map_err(|error| {
        let ticket_id = ticket["id"].as_str().unwrap_or_default();
        format!("Quick-start stopped after creating Task {task_id} and Ticket {ticket_id}. {error}")
    })
}

fn display_line(record: &Value) -> String {
    context::display_line(record)
}

fn show_brief(brief: &Value) {
    println!("{}", context::format_brief(brief));
}

pub async fn run(home: &Path, group: &str, args: &[String]) -> CliResult<()> {
    if group == "work"
        && args
            .first()
            .is_none_or(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!(
            "Usage: ttjcore work <list|projects|workers|brief|quick-start|start|done|block|wait|handoff|finding|artifact|watch|board|context-mode> [--help]"
        );
        return Ok(());
    }
    let sub = args
        .first()
        .map(String::as_str)
        .ok_or("A subcommand is required")?;
    let args = &args[1..];
    let nested = group == "work" && matches!(sub, "handoff" | "finding" | "artifact" | "watch");
    let prefix = if nested {
        format!("work {sub}")
    } else {
        group.to_owned()
    };
    let (group, sub, args) = if nested {
        if args
            .first()
            .is_none_or(|arg| matches!(arg.as_str(), "--help" | "-h"))
        {
            let actions = match sub {
                "handoff" => "set|clear",
                "finding" => "report|list|get|triage",
                "artifact" => "create|get|list|update",
                _ => "upsert|list|clear",
            };
            println!("Usage: ttjcore {prefix} <{actions}> [--help]");
            return Ok(());
        }
        (sub, args[0].as_str(), &args[1..])
    } else {
        (group, sub, args)
    };
    let syntax = match (group, sub) {
        ("work", "list") => Some("[--project ID] [--active] [--json]"),
        ("work", "projects" | "workers") => Some("[--json]"),
        ("work", "brief") => Some("TICKET-OR-JOB [--path PATH ...] [--status STATUS] [--json]"),
        ("work", "quick-start") => Some(
            "--project ID --worker ID --title TEXT --criteria TEXT [--criteria TEXT ...] [--job TITLE[::CRITERIA...] ...] [--path PATH ...] [--exclusion TEXT ...] [--permission TEXT ...] [--noask] [--json]",
        ),
        ("work", "start") => Some("TICKET-OR-JOB --actor ID [--json]"),
        ("work", "done") => {
            Some("JOB --actor ID --result TEXT [--artifact URI ...] [--complete-task] [--json]")
        }
        ("work", "block") => Some(
            "TICKET-OR-JOB --actor ID (--kind | --category | --block) KIND --reason TEXT [--resume TEXT] [--json]",
        ),
        ("work", "board") => Some("PROJECT [--json]"),
        ("work", "context-mode") => Some("[off|ticket|job] [--json]"),
        ("work", "wait") => Some(
            "RUN --actor ID [--target VALUE] [--condition TEXT] [--since TIME] [--timeout TIME] [--resolved TIME] [--watch JSON] [--json]",
        ),
        ("handoff", "set") => Some("TICKET --actor ID --content TEXT [--json]"),
        ("handoff" | "watch", "clear") => Some("ID --actor ID [--json]"),
        ("finding", "report") => Some(
            "--project ID --actor ID --kind KIND --summary TEXT [--detail TEXT] [--ticket ID ...] [--path PATH ...] [--json]",
        ),
        ("finding", "triage") => {
            Some("FINDING --actor ID --status STATUS [--reason TEXT] [--ticket ID ...] [--json]")
        }
        ("finding" | "artifact", "get") => Some("ID [--json]"),
        ("finding" | "artifact", "list") => Some("--project ID [--status STATUS] [--json]"),
        ("artifact", "create") => Some(
            "--project ID --actor ID --title TEXT --kind KIND --uri URI --summary TEXT [--task ID] [--job ID] [--prev ID] [--json]",
        ),
        ("artifact", "update") => Some(
            "ARTIFACT --actor ID [--title TEXT] [--kind KIND] [--uri URI] [--summary TEXT] [--status STATUS] [--json]",
        ),
        ("watch", "upsert") => Some(
            "--project ID --actor ID --kind KIND --target TEXT [--id ID] [--ticket ID] [--job ID] [--url URL] [--title TEXT] [--condition TEXT] [--status STATUS] [--meta JSON] [--json]",
        ),
        ("watch", "list") => Some("[--project ID] [--active] [--json]"),
        ("icons", "list") => Some("[--project ID] [--json]"),
        _ => None,
    };
    let usage = syntax.map(|syntax| format!("Usage: ttjcore {prefix} {sub} {syntax}"));
    if let Some(usage) = &usage
        && args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("{usage}");
        return Ok(());
    }
    match run_command(home, group, sub, args).await {
        Err(error) if error.starts_with("Unknown option ") && usage.is_some() => {
            Err(format!("{error}\n{}", usage.unwrap()))
        }
        result => result,
    }
}

async fn run_command(home: &Path, group: &str, sub: &str, args: &[String]) -> CliResult<()> {
    let (result, json_output) = match (group, sub) {
        ("work", "list") => {
            let opts = Options::parse(args, false, &["--json", "--active"], &["--project"], &[])?;
            let mut params = json!({"active":opts.has("--active"),"summary":true});
            opts.copy("--project", &mut params, "project");
            (call(home, "ticket.list", params).await?, opts.has("--json"))
        }
        ("work", "projects" | "workers") => {
            let opts = Options::parse(args, false, &["--json"], &[], &[])?;
            let (method, params) = if sub == "projects" {
                ("project.list", json!({"summary":true}))
            } else {
                ("worker.list", json!({}))
            };
            (call(home, method, params).await?, opts.has("--json"))
        }
        ("work", "brief") => {
            let opts = Options::parse(args, true, &["--json"], &["--status"], &["--path"])?;
            let mut params = json!({"id":opts.id.unwrap(),"paths":opts.all("--path")});
            opts.copy("--status", &mut params, "status");
            (
                call(home, "ticket.brief", params).await?,
                opts.has("--json"),
            )
        }
        ("work", "quick-start") => {
            let opts = Options::parse(
                args,
                false,
                &["--json", "--noask"],
                &["--project", "--worker", "--title"],
                &[
                    "--criteria",
                    "--job",
                    "--path",
                    "--exclusion",
                    "--permission",
                ],
            )?;
            (quick_start(home, &opts).await?, opts.has("--json"))
        }
        ("work", "start") => {
            let opts = Options::parse(args, true, &["--json"], &["--actor"], &[])?;
            let actor = opts.require("--actor")?;
            let current = brief(home, opts.id.unwrap()).await?;
            (
                start_job(home, &current["job"], actor).await?,
                opts.has("--json"),
            )
        }
        ("work", "context-mode") => {
            let mut mode_arg: Option<&str> = None;
            let mut json_flag = false;
            for raw in args {
                match raw.as_str() {
                    "--json" if !json_flag => json_flag = true,
                    "--json" => return Err("Repeated option --json".into()),
                    other if other.starts_with('-') => {
                        return Err(format!("Unknown option {other}"));
                    }
                    other if mode_arg.is_none() => mode_arg = Some(other),
                    _ => return Err("Specify at most one context_mode (off, ticket, or job)".into()),
                }
            }
            let mode = if let Some(raw) = mode_arg {
                let parsed = ContextMode::parse(raw)?;
                context::write_mode(home, parsed).map_err(|error| error.to_string())?
            } else {
                context::read_mode(home).map_err(|error| error.to_string())?
            };
            if json_flag {
                println!("{}", json!({"context_mode": mode.as_str()}));
            } else {
                println!("{mode}");
            }
            return Ok(());
        }
        ("work", "done") => {
            let opts = Options::parse(
                args,
                true,
                &["--json", "--complete-task"],
                &["--actor", "--result"],
                &["--artifact"],
            )?;
            let id = opts.id.unwrap();
            if !id.starts_with("job-") {
                return Err("work done requires a Job ID".into());
            }
            let actor = opts.require("--actor")?;
            let result = opts.require("--result")?;
            let job = get(home, id).await?;
            let mut params = json!({"actor":[actor],"id":id,"revision":job["revision"],"status":"completed",
                "result":result,"complete_task":opts.has("--complete-task")});
            if opts.has("--artifact") {
                let mut seen = std::collections::BTreeSet::new();
                params["evidence"] = json!(
                    opts.all("--artifact")
                        .iter()
                        .copied()
                        .filter(|uri| seen.insert(*uri))
                        .map(|uri| {
                            if ttjcore::document::is_id_of("artifact", uri) {
                                json!(uri)
                            } else {
                                let kind =
                                    if uri.starts_with("https://") || uri.starts_with("http://") {
                                        "url"
                                    } else {
                                        "file"
                                    };
                                json!({"title":uri,"kind":kind,"uri":uri,"summary":uri})
                            }
                        })
                        .collect::<Vec<_>>()
                );
            }
            let mut value = call(home, "status.set", params).await?["value"].clone();
            let mode = context::read_mode(home).unwrap_or(ContextMode::Off);
            let transition = if mode != ContextMode::Off {
                call(
                    home,
                    "context.transition",
                    json!({"id": id, "actor": actor}),
                )
                .await
                .ok()
                .filter(|item| item["should_propose"] == true)
            } else {
                None
            };
            if opts.has("--json") {
                if let Some(transition) = transition
                    && let Some(obj) = value.as_object_mut()
                {
                    obj.insert("context_transition".to_owned(), transition);
                }
                println!("{value}");
            } else {
                println!("{}", display_line(value.get("record").unwrap_or(&value)));
                if let Some(transition) = transition
                    && let Some(notice) = context::format_transition_notice(&transition)
                {
                    println!("\n{notice}");
                }
            }
            return Ok(());
        }
        ("work", "block") => {
            let opts = Options::parse(
                args,
                true,
                &["--json"],
                &[
                    "--actor",
                    "--kind",
                    "--category",
                    "--block",
                    "--reason",
                    "--resume",
                ],
                &[],
            )?;
            let id = opts.id.unwrap();
            let actor = opts.require("--actor")?;
            let reason = opts.require("--reason")?;
            let kinds: Vec<_> = ["--kind", "--category", "--block"]
                .into_iter()
                .filter_map(|key| opts.get(key))
                .collect();
            let [kind] = kinds.as_slice() else {
                return Err("Specify one of --kind, --category or --block".into());
            };
            if !(id.starts_with("tkt-") || id.starts_with("job-")) {
                return Err("Use a Ticket or Job ID".into());
            }
            let target = get(home, id).await?;
            let mut params = json!({"actor":[actor],"id":id,"revision":target["revision"],
                "status":"blocked","block":kind,"reason":reason});
            opts.copy("--resume", &mut params, "resume");
            (
                call(home, "status.set", params).await?["value"].clone(),
                opts.has("--json"),
            )
        }
        ("finding", "report") => {
            let opts = Options::parse(
                args,
                false,
                &["--json"],
                &["--project", "--actor", "--kind", "--summary", "--detail"],
                &["--path", "--ticket"],
            )?;
            let mut params = json!({"project":opts.require("--project")?,"actor":[opts.require("--actor")?],
                "kind":opts.require("--kind")?,"summary":opts.require("--summary")?,
                "paths":opts.all("--path"),"tickets":opts.all("--ticket")});
            opts.copy("--detail", &mut params, "detail");
            (
                call(home, "finding.report", params).await?["value"].clone(),
                opts.has("--json"),
            )
        }
        ("finding" | "icons" | "watch" | "artifact", "list") => {
            let (flags, keys): (&[_], &[_]) = match group {
                "watch" => (&["--json", "--active"], &["--project"]),
                "finding" | "artifact" => (&["--json"], &["--project", "--status"]),
                _ => (&["--json"], &["--project"]),
            };
            let opts = Options::parse(args, false, flags, keys, &[])?;
            let mut params = json!({});
            if matches!(group, "finding" | "artifact") {
                opts.require("--project")?;
            }
            opts.copy(
                "--project",
                &mut params,
                if group == "artifact" {
                    "parent"
                } else {
                    "project"
                },
            );
            opts.copy("--status", &mut params, "status");
            if opts.has("--active") {
                params["active"] = json!(true);
            }
            (
                call(home, &format!("{group}.list"), params).await?,
                opts.has("--json"),
            )
        }
        ("work", "board") | ("finding" | "artifact", "get") => {
            let opts = Options::parse(args, true, &["--json"], &[], &[])?;
            let method = if group == "work" {
                "project.board".into()
            } else {
                format!("{group}.get")
            };
            (
                call(home, &method, json!({"id":opts.id.unwrap()})).await?,
                opts.has("--json"),
            )
        }
        ("work", "wait")
        | ("handoff", "set" | "clear")
        | ("finding", "triage")
        | ("watch", "clear") => {
            let (method, flags): (&str, &[_]) = match (group, sub) {
                ("work", _) => (
                    "run.wait",
                    &[
                        "--target",
                        "--condition",
                        "--since",
                        "--timeout",
                        "--resolved",
                        "--watch",
                    ],
                ),
                ("handoff", "set") => ("handoff.set", &["--content"]),
                ("handoff", _) => ("handoff.clear", &[]),
                ("finding", _) => ("finding.triage", &["--status", "--reason"]),
                _ => ("watch.clear", &[]),
            };
            let mut keys = vec!["--actor"];
            keys.extend(flags);
            let repeated: &[_] = if group == "finding" {
                &["--ticket"]
            } else {
                &[]
            };
            let opts = Options::parse(args, true, &["--json"], &keys, repeated)?;
            let id = opts.id.unwrap();
            let mut params = json!({"id":id,"actor":[opts.require("--actor")?]});
            if method != "watch.clear" {
                params["revision"] = get(home, id).await?["revision"].clone();
            }
            if method == "run.wait" {
                let mut wait = json!({});
                for flag in flags.iter().filter(|flag| **flag != "--watch") {
                    opts.copy(flag, &mut wait, &flag[2..]);
                }
                if let Some(watch) = opts.get("--watch") {
                    wait["watch"] =
                        serde_json::from_str(watch).map_err(|_| "--watch requires JSON")?;
                }
                params["wait"] = wait;
            } else {
                for flag in flags {
                    opts.copy(flag, &mut params, &flag[2..]);
                }
                if group == "finding" {
                    params["tickets"] = json!(opts.all("--ticket"));
                }
            }
            (
                call(home, method, params).await?["value"].clone(),
                opts.has("--json"),
            )
        }
        ("artifact", "create" | "update") | ("watch", "upsert") => {
            let create = sub == "create";
            let update = sub == "update";
            let fields: &[_] = match (group, sub) {
                ("artifact", "create") => &[
                    "--title",
                    "--kind",
                    "--uri",
                    "--summary",
                    "--task",
                    "--job",
                    "--prev",
                ],
                ("artifact", _) => &["--title", "--kind", "--uri", "--summary", "--status"],
                _ => &[
                    "--kind",
                    "--target",
                    "--id",
                    "--ticket",
                    "--job",
                    "--url",
                    "--title",
                    "--condition",
                    "--status",
                    "--meta",
                ],
            };
            let mut keys = vec!["--actor"];
            if !update {
                keys.push("--project");
            }
            keys.extend(fields);
            let opts = Options::parse(args, update, &["--json"], &keys, &[])?;
            let mut values = json!({});
            for field in fields.iter().filter(|field| **field != "--meta") {
                opts.copy(field, &mut values, &field[2..]);
            }
            let actor = opts.require("--actor")?;
            let params = if create {
                json!({"actor":[actor],"parent":opts.require("--project")?,"record":values})
            } else if update {
                let id = opts.id.unwrap();
                json!({"actor":[actor],"id":id,"revision":get(home, id).await?["revision"],"patch":values})
            } else {
                values["actor"] = json!([actor]);
                values["project"] = json!(opts.require("--project")?);
                if let Some(meta) = opts.get("--meta") {
                    values["meta"] =
                        serde_json::from_str(meta).map_err(|_| "--meta requires JSON")?;
                }
                values
            };
            (
                call(home, &format!("{group}.{sub}"), params).await?["value"].clone(),
                opts.has("--json"),
            )
        }
        _ => return Err(format!("Unknown command {group} {sub}")),
    };
    if json_output {
        println!("{result}");
    } else if result.get("context").is_some() {
        show_brief(&result);
    } else if let Some(tasks) = result["tasks"].as_array() {
        for task in tasks {
            println!("{}", display_line(&task["task"]["record"]));
            for ticket in task["tickets"].as_array().into_iter().flatten() {
                println!("  {}", display_line(&ticket["ticket"]["record"]));
                for job in ticket["jobs"].as_array().into_iter().flatten() {
                    println!("    {}", display_line(&job["record"]));
                }
            }
        }
        println!(
            "Completed {}  Canceled {}",
            result["completed"], result["canceled"]
        );
    } else if let Some(items) = result["items"].as_array() {
        for item in items {
            let record = item.get("record").unwrap_or(item);
            if group == "work" && matches!(sub, "projects" | "workers") {
                let id = record["id"].as_str().unwrap_or_default();
                let name = record["name"].as_str().unwrap_or_default();
                let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                println!("{id} {name}");
            } else {
                println!("{}", display_line(record));
            }
        }
    } else if let Some(standard) = result["standard"].as_array() {
        println!(
            "{}",
            standard
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        );
        for item in result["custom"].as_array().into_iter().flatten() {
            println!("{}", display_line(item));
        }
    } else if let Some(finding) = result.get("finding") {
        println!(
            "{} {}",
            if result["duplicate"] == true {
                "duplicate"
            } else {
                "reported"
            },
            display_line(&finding["record"])
        );
    } else {
        println!("{}", display_line(result.get("record").unwrap_or(&result)));
    }
    Ok(())
}
