mod work_cli;

use serde_json::{Value, json};
use ttjcore::{PROTOCOL_VERSION, autostart, ipc, profile, startup};
const HELP: &str = "TTJCore: TTJ 2.0.0 local CLI and shared IPC service
Usage:
  ttjcore [--profile NAME | --home DIR] ensure
  ttjcore [--profile NAME | --home DIR] autostart register|unregister
  ttjcore init
  ttjcore migrate
  ttjcore serve
  ttjcore stop
  ttjcore methods [--names | PREFIX-OR-NAME]
  ttjcore call METHOD [--params JSON | --file FILE]
  ttjcore rpc
  ttjcore watch TICKET [--osc7501]
  ttjcore work list [--project ID] [--active]
  ttjcore work projects|workers [--json]
  ttjcore work brief TICKET-OR-JOB
  ttjcore work quick-start --project ID --worker ID --title TEXT --criteria TEXT [--job SPEC ...] [--path PATH ...]
  ttjcore work start TICKET-OR-JOB --actor ID
  ttjcore work done JOB --actor ID --result TEXT [--artifact URI ...] [--complete-task]
  ttjcore work block ID --actor ID --category KIND --reason TEXT
  ttjcore work context-mode [off|ticket|job] [--json]
  ttjcore work wait|handoff|finding|artifact|watch|board --help
  ttjcore finding report --project ID --actor ID --kind issue|proposal --summary TEXT [--path PATH ...] [--detail TEXT] [--ticket ID]
  ttjcore finding list --project ID [--status STATUS]
  ttjcore icons list [--project ID]
  ttjcore watch list [--project ID] [--active]
Work, Finding, icons and Watch list commands accept --json.
  ttjcore export PROJECT (--file FILE | --directory DIR)
  ttjcore import --file FILE [--file FILE ...] --actor JSON [--reason TEXT] [--operation ID]
Environment:
  --profile NAME selects profiles/NAME next to the executable.
  config.json in the profile configures the DB and management actors.
  TTJCORE_DATABASE_URL selects SQLite (default) or PostgreSQL without config.json.
  TTJCORE_HOME selects the local Core profile for every command.
  TTJCORE_NO_AUTOSTART=1 or a no-autostart file in the profile blocks ensure from starting Core.
serve owns the DB; call and rpc connect to the running Core without TCP.
rpc bridges JSON-RPC requests, responses and ttj.changed notifications over stdio.
Mutations need actor; methods lists required fields. Use operation for retries and revision for updates.
";
#[tokio::main]
async fn main() {
    if let Err(message) = run().await {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
async fn run() -> std::result::Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let home = if args
        .first()
        .is_some_and(|arg| matches!(arg.as_str(), "--home" | "--profile"))
    {
        if args.len() < 3 {
            return Err("A profile selector requires a value and command".into());
        }
        let value = args.remove(1);
        if args.remove(0) == "--profile" {
            profile::installed(&value).map_err(|error| error.to_string())?
        } else {
            std::path::PathBuf::from(value)
        }
    } else {
        ipc::home().map_err(|_| "Cannot locate Core profile")?
    };
    let command = args.first().map(String::as_str).unwrap_or("--help");
    if command == "ensure" {
        if args.len() > 1 && args[1..] != ["--saved"] {
            return Err("Use ensure [--saved]".into());
        }
        startup::ensure_profile(&home, args.len() == 2)
            .await
            .map_err(|error| error.to_string())?;
        println!("{}", json!({"protocol":PROTOCOL_VERSION,"ready":true}));
        return Ok(());
    }
    if matches!(command, "--help" | "-h" | "help") {
        print!("{HELP}");
        return Ok(());
    }
    if matches!(command, "--version" | "-V") {
        println!("ttjcore {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if command == "methods" {
        let discovery = ttjcore::store::discover();
        let methods = discovery["methods"].as_array().unwrap();
        let output = match &args[1..] {
            [] => json!({"protocol":PROTOCOL_VERSION,"result":discovery}),
            [flag] if flag == "--names" => {
                let names: Vec<_> = methods.iter().map(|method| &method["name"]).collect();
                json!({"protocol":PROTOCOL_VERSION,"methods":names})
            }
            [filter] if !filter.starts_with('-') && !filter.is_empty() => {
                let matches: Vec<_> =
                    if let Some(exact) = methods.iter().find(|method| method["name"] == *filter) {
                        vec![exact]
                    } else {
                        methods
                            .iter()
                            .filter(|method| method["name"].as_str().unwrap().starts_with(filter))
                            .collect()
                    };
                json!({"protocol":PROTOCOL_VERSION,"result":{"methods":matches}})
            }
            _ => return Err("Use methods [--names | PREFIX-OR-NAME]".into()),
        };
        println!("{output}");
        return Ok(());
    }
    if command == "migrate" {
        if args.len() != 1 {
            return Err("Use migrate with the selected profile".into());
        }
        let (migrated, was_running) = startup::migrate(&home).await?;
        println!(
            "{}",
            json!({"protocol":PROTOCOL_VERSION,"migrated":migrated,"was_running":was_running})
        );
        return Ok(());
    }
    if matches!(command, "init" | "serve") {
        if args.len() > 1 && (command != "serve" || args[1..] != ["--saved"]) {
            return Err("Use init or serve [--saved]".into());
        }
        startup::run_foreground(&home, command == "init", args.len() == 2)
            .await
            .map_err(|error| error.to_string())?;
        if command == "init" {
            println!(
                "{}",
                json!({"protocol":PROTOCOL_VERSION,"initialized":true})
            );
            return Ok(());
        }
        return Ok(());
    }
    if command == "stop" {
        if args.len() != 1 {
            return Err("Use stop with the selected profile".into());
        }
        let response = ipc::stop(&home).await.map_err(|error| error.to_string())?;
        println!("{response}");
        return Ok(());
    }
    if command == "autostart" {
        let register = match &args[1..] {
            [action] if action == "register" => true,
            [action] if action == "unregister" => false,
            _ => return Err("Use autostart register|unregister".into()),
        };
        autostart::update(&home, register).map_err(|error| error.to_string())?;
        println!(
            "{}",
            json!({"protocol":PROTOCOL_VERSION,"registered":register})
        );
        return Ok(());
    }
    if command == "rpc" {
        return ipc::bridge(&home).await.map_err(|e| e.to_string());
    }
    if matches!(command, "work" | "finding" | "icons")
        || command == "watch" && args.get(1).is_some_and(|arg| arg == "list")
    {
        return work_cli::run(&home, command, &args[1..]).await;
    }
    if command == "watch" {
        if args.len() < 2 || args.len() > 3 || args.len() == 3 && args[2] != "--osc7501" {
            return Err("Use watch TICKET [--osc7501]".into());
        }
        return ttjcore::progress::watch(&home, &args[1], args.len() == 3)
            .await
            .map_err(|e| e.to_string());
    }
    if command == "export" {
        if args.len() != 4 || !matches!(args[2].as_str(), "--file" | "--directory") {
            return Err("Use export PROJECT (--file FILE | --directory DIR)".into());
        }
        let response = ipc::call(&home, json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":"document.export","params":{"project":args[1]}})).await.map_err(|e| e.to_string())?;
        if let Some(error) = response.get("error") {
            return Err(error.to_string());
        }
        let document =
            ttjcore::document::Document::parse(&response["result"]).map_err(|e| e.message)?;
        if args[2] == "--file" {
            document.write(&args[3]).map_err(|e| e.message)?;
        } else {
            document.write_split(&args[3]).map_err(|e| e.message)?;
        }
        println!("{}", json!({"protocol":PROTOCOL_VERSION,"exported":true}));
        return Ok(());
    }
    if command == "import" {
        let mut documents = vec![];
        let mut params = json!({});
        let mut index = 1;
        while index < args.len() {
            let key = &args[index];
            let value = args.get(index + 1).ok_or("Import options require values")?;
            match key.as_str() {
                "--file" => documents.push(ttjcore::document::Document::read(value).map_err(|e| e.message)?.to_value()),
                "--actor" => params["actor"] = serde_json::from_str(value).map_err(|_| "actor must be a JSON array")?,
                "--reason" => params["reason"] = json!(value),
                "--operation" => params["operation"] = json!(value),
                _ => return Err("Use import --file FILE [--file FILE ...] --actor JSON [--reason TEXT] [--operation ID]".into()),
            }
            index += 2;
        }
        if documents.is_empty() {
            return Err("import requires at least one --file".into());
        }
        params["documents"] = json!(documents);
        let response = ipc::call(&home, json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":"document.import","params":params})).await.map_err(|e| e.to_string())?;
        println!("{response}");
        if response.get("error").is_some() {
            std::process::exit(2);
        }
        return Ok(());
    }
    if command != "call" {
        return Err("Unknown command. Use ttjcore --help".into());
    }
    let method = args.get(1).ok_or("call requires a method")?;
    let params = match args.get(2).map(String::as_str) {
        None => json!({}),
        Some("--params") if args.len() == 4 => {
            serde_json::from_str::<Value>(&args[3]).map_err(|_| "Invalid params JSON")?
        }
        Some("--file") if args.len() == 4 => {
            let text = std::fs::read_to_string(&args[3]).map_err(|_| "Cannot read params file")?;
            serde_json::from_str(&text).map_err(|_| "Invalid params JSON")?
        }
        _ => return Err("Use --params JSON or --file FILE".into()),
    };
    let request =
        json!({"jsonrpc":"2.0","protocol":PROTOCOL_VERSION,"id":1,"method":method,"params":params});
    let response = ipc::call(&home.clone(), request)
        .await
        .map_err(|e| e.to_string())?;
    println!("{response}");
    if response.get("error").is_some() {
        std::process::exit(2);
    }
    Ok(())
}
