use crate::{ipc, profile};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fmt, io,
    path::{Path, PathBuf},
};

pub const PREFERENCES_FILE: &str = "preferences.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContextMode {
    #[default]
    Off,
    Ticket,
    Job,
}

impl ContextMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "off" => Ok(Self::Off),
            "ticket" => Ok(Self::Ticket),
            "job" => Ok(Self::Job),
            other => Err(format!(
                "Invalid context_mode '{other}'; expected one of: off, ticket, job"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Ticket => "ticket",
            Self::Job => "job",
        }
    }
}

impl fmt::Display for ContextMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    #[serde(default)]
    pub context_mode: ContextMode,
}

pub fn preferences_path(home: &Path) -> PathBuf {
    home.join(PREFERENCES_FILE)
}

pub fn read_mode(home: &Path) -> io::Result<ContextMode> {
    let path = preferences_path(home);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let prefs: Preferences = serde_json::from_slice(&bytes)
                .map_err(|_| io::Error::other("Invalid profile preferences.json"))?;
            Ok(prefs.context_mode)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(ContextMode::Off),
        Err(_) => Err(io::Error::other("Cannot read profile preferences.json")),
    }
}

pub fn write_mode(home: &Path, mode: ContextMode) -> io::Result<ContextMode> {
    use std::io::Write;
    ipc::prepare_home(home)?;
    let prefs = Preferences { context_mode: mode };
    let serialized = serde_json::to_string_pretty(&prefs)?;
    let temporary = home.join(format!("preferences-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = (|| -> io::Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(serialized.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, preferences_path(home)) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(mode)
}

fn default_os_home() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")?;
    #[cfg(not(windows))]
    let base = std::env::var_os("HOME")?;
    Some(PathBuf::from(base).join(".ttjcore"))
}

fn quote_cli_arg(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '\\'))
    {
        value.to_owned()
    } else {
        format!("\"{}\"", value.replace('"', "\\\""))
    }
}

pub fn profile_selector(home: Option<&Path>) -> Option<String> {
    let home = home?;
    if let Some(name) = profile::installed_name(home) {
        return Some(format!("--profile {name}"));
    }
    let resolved = profile::absolute(home).unwrap_or_else(|_| home.to_path_buf());
    if let Some(default_home) = default_os_home() {
        let resolved_default = profile::absolute(&default_home).unwrap_or(default_home);
        if resolved == resolved_default {
            return None;
        }
    }
    Some(format!(
        "--home {}",
        quote_cli_arg(&resolved.to_string_lossy())
    ))
}

pub fn build_resume_prompt(
    worker: &str,
    ticket_id: &str,
    job_id: &str,
    selector: Option<&str>,
) -> String {
    let brief_cmd = match selector {
        Some(sel) if !sel.trim().is_empty() => format!("ttjcore {sel} work brief {job_id}"),
        _ => format!("ttjcore work brief {job_id}"),
    };
    format!(
        "TTJCoreを使用して指定された作業を継続してください。\n\
Worker: {worker}\n\
Ticket: {ticket_id}\n\
Job: {job_id}\n\
{brief_cmd}\n\
上記の作業文脈、完了条件、権限、対象範囲を確認し、\n\
既存のTicket・Jobを使用して作業を継続してください。\n\
不要なTask・Ticket・Jobを新規作成しないでください。"
    )
}

pub fn display_line(record: &Value) -> String {
    let mut parts = Vec::new();
    for names in [
        &["id", "key"][..],
        &["status"],
        &["title", "summary", "label", "target"],
        &["kind"],
        &["url"],
    ] {
        if let Some(value) = names.iter().find_map(|key| record[*key].as_str()) {
            parts.push(value);
        }
    }
    parts.join(" ")
}

pub fn format_brief(brief: &Value) -> String {
    let mut lines = Vec::new();
    let task = &brief["task"]["record"];
    let ticket = &brief["ticket"]["record"];
    let job = &brief["job"]["record"];
    lines.push(format!(
        "project {}",
        brief["project"].as_str().unwrap_or_default()
    ));
    for (label, row) in [
        ("task", task),
        ("ticket", ticket),
        ("job", job),
        ("run", &brief["run"]["record"]),
    ] {
        if !row.is_null() {
            lines.push(format!("{label} {}", display_line(row)));
        }
    }
    for (label, data) in [
        ("task criteria", &task["criteria"]),
        ("job criteria", &job["criteria"]),
        ("exclusion", &ticket["exclusions"]),
        ("permission", &ticket["permissions"]),
        ("context", &brief["context"]),
    ] {
        for line in data
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            lines.push(format!("{label} {line}"));
        }
    }
    if ticket["noask"] == true {
        lines.push("noask".to_owned());
    }
    for (label, field) in [
        ("instructions", &job["instructions"]),
        ("result", &job["result"]),
        ("resume", &job["resume"]),
        ("block", &job["block"]),
        ("ticket block", &ticket["block"]),
        ("run result", &brief["run"]["record"]["result"]),
    ] {
        if let Some(text) = field.as_str() {
            lines.push(format!("{label} {text}"));
        }
    }
    for (label, ids) in [
        ("artifact", &task["artifacts"]),
        ("evidence", &job["evidence"]),
    ] {
        for id in ids
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            lines.push(format!("{label} {id}"));
        }
    }
    for finding in brief["findings"].as_array().into_iter().flatten() {
        lines.push(format!("finding {}", display_line(finding)));
    }
    lines.join("\n")
}

pub fn brief_size(brief: &Value) -> Value {
    let rendered = format_brief(brief);
    json!({
        "chars": rendered.chars().count(),
        "bytes": rendered.len(),
    })
}

pub fn format_transition_notice(transition: &Value) -> Option<String> {
    if transition["should_propose"] != true {
        return None;
    }
    let boundary = transition["boundary"].as_str().unwrap_or("ticket");
    let subject = if boundary == "job" { "Job" } else { "Ticket" };
    let mut out = String::new();
    out.push_str(&format!("{subject}が完了しました。\n"));
    out.push_str(&format!(
        "現在の設定では、次の{subject}を新規セッションで開始することで、\n不要なコンテキストの蓄積を抑えられます。\n"
    ));
    out.push_str("・新規セッションで再開する\n");
    out.push_str("・現在のセッションで継続する\n");
    if transition["selection"] == "unique"
        && let Some(prompt) = transition["next"]["resume_prompt"].as_str()
    {
        if let (Some(chars), Some(bytes)) = (
            transition["next"]["brief_size"]["chars"].as_u64(),
            transition["next"]["brief_size"]["bytes"].as_u64(),
        ) {
            out.push_str(&format!("Briefサイズ: {chars}文字 / {bytes} bytes\n"));
        }
        out.push_str("新規セッションで再開する場合は、以下の指示を使用してください。\n\n");
        out.push_str(prompt);
    } else if let Some(candidates) = transition["candidates"].as_array()
        && !candidates.is_empty()
    {
        out.push_str("実行可能な次の候補が複数あります。対象を選択してください。\n");
        for item in candidates {
            let ticket_id = item["ticket_id"].as_str().unwrap_or_default();
            let title = item["ticket_title"].as_str().unwrap_or_default();
            let job_id = item["job_id"].as_str().unwrap_or_default();
            out.push_str(&format!("- {ticket_id} ({job_id}): {title}\n"));
        }
        out.pop();
    }
    Some(out)
}
