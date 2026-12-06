//! TTJ 2.0.0 JSON document model.
//!
//! A TTJ document always uses the same root schema: `protocol`, `workers[]`,
//! the single `project` object (with `knowledges[]` and `tasks[]`)
//! and the root `tickets[]` (with `jobs[].runs[]`). Empty arrays and an absent
//! `project` are omitted on output and read back as empty, so one schema covers
//! both a single combined file and Task/Ticket split files.
use crate::{PROTOCOL_VERSION, Result, invalid, rule, supported_protocol};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Record kinds with generated TTJ IDs.
pub const ID_KINDS: [(&str, &str); 9] = [
    ("project", "pj"),
    ("task", "tsk"),
    ("ticket", "tkt"),
    ("job", "job"),
    ("run", "run"),
    ("worker", "wkr"),
    ("knowledge", "knw"),
    ("artifact", "art"),
    ("finding", "fnd"),
];
pub const STATUSES: [&str; 7] = [
    "todo",
    "doing",
    "waiting",
    "paused",
    "blocked",
    "completed",
    "canceled",
];

pub fn prefix(kind: &str) -> Option<&'static str> {
    ID_KINDS.iter().find(|(k, _)| *k == kind).map(|(_, p)| *p)
}
pub fn is_id(id: &str) -> bool {
    ID_KINDS.iter().any(|(kind, _)| is_id_of(kind, id))
}
pub fn is_id_of(kind: &str, id: &str) -> bool {
    let Some(prefix) = prefix(kind) else {
        return false;
    };
    let Some(rest) = id.strip_prefix(prefix).and_then(|r| r.strip_prefix('-')) else {
        return false;
    };
    if kind == "worker" {
        return rest.len() == 9 && rest.bytes().all(|byte| byte.is_ascii_alphanumeric());
    }
    if matches!(kind, "knowledge" | "artifact" | "finding")
        && !rest.is_empty()
        && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return true;
    }
    if kind == "finding" && uuid::Uuid::parse_str(rest).is_ok_and(|id| id.get_version_num() == 4) {
        return true;
    }
    let Some((series, number)) = rest.split_once('-') else {
        return false;
    };
    matches!(series.len(), 6 | 8)
        && series.bytes().all(|c| c.is_ascii_alphanumeric())
        && positive_increment(number)
}

fn positive_increment(number: &str) -> bool {
    matches!(number.as_bytes().first(), Some(b'1'..=b'9'))
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

/// Splits a TTJ ID into its series and increment for natural ordering.
pub fn sequence(id: &str) -> Option<(&str, u64)> {
    let (head, number) = id.rsplit_once('-')?;
    if head == "wkr" {
        return None;
    }
    Some((head, number.parse().ok()?))
}

fn fail(message: impl Into<String>) -> crate::Error {
    invalid(message)
}
fn id_field(kind: &str, field: &str, id: &str) -> Result<()> {
    if is_id_of(kind, id) {
        Ok(())
    } else {
        Err(fail(format!("{field} must be a valid {kind} ID")))
    }
}
fn non_empty(field: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(fail(format!("{field} must be a non-empty string")))
    } else {
        Ok(())
    }
}
fn optional_text(field: &str, value: &Option<String>) -> Result<()> {
    value.as_deref().map_or(Ok(()), |v| non_empty(field, v))
}
fn texts(field: &str, values: &[String], required: bool) -> Result<()> {
    if required && values.is_empty() {
        return Err(fail(format!("{field} must not be empty")));
    }
    let mut seen = BTreeSet::new();
    for value in values {
        non_empty(field, value)
            .map_err(|_| fail(format!("{field} must contain non-empty strings")))?;
        if !seen.insert(value) {
            return Err(fail(format!("{field} contains duplicates")));
        }
    }
    Ok(())
}
pub fn datetime(field: &str, value: &str) -> Result<()> {
    OffsetDateTime::parse(value, &Rfc3339)
        .map(|_| ())
        .map_err(|_| fail(format!("{field} needs a valid timezone-qualified datetime")))
}
fn optional_datetime(field: &str, value: &Option<String>) -> Result<()> {
    value.as_deref().map_or(Ok(()), |v| datetime(field, v))
}
fn status(value: &str) -> Result<()> {
    if STATUSES.contains(&value) {
        Ok(())
    } else {
        Err(fail(
            "status must be todo, doing, waiting, paused, blocked, completed or canceled",
        ))
    }
}
fn todo() -> String {
    "todo".into()
}
fn active() -> String {
    "active".into()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workers: Vec<Worker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tickets: Vec<Ticket>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worker {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knowledges: Vec<Knowledge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Knowledge {
    pub id: String,
    #[serde(default = "active")]
    pub status: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev: Option<String>,
}

pub(crate) fn check_knowledge_status(status: Option<&str>) -> Result<()> {
    if matches!(status, Some("active" | "replaced")) {
        Ok(())
    } else {
        Err(invalid("Status must be active or replaced"))
    }
}

pub(crate) fn check_block(status: &str, block: Option<&str>) -> Result<()> {
    match (status, block) {
        ("blocked", Some("ambiguity" | "defect" | "dependency" | "external")) => Ok(()),
        ("blocked", _) => Err(invalid(
            "Blocked work requires block: ambiguity, defect, dependency or external",
        )),
        (_, None) => Ok(()),
        _ => Err(invalid("block is only valid for blocked work")),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knowledges: Vec<String>,
    #[serde(default = "todo")]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ticket {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noask: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    pub id: String,
    pub task: String,
    pub worker: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appended: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knowledges: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclusions: Vec<String>,
    #[serde(default = "todo")]
    pub status: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<Ref>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<Handoff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<Job>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ref {
    pub ticket: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    pub id: String,
    pub title: String,
    pub criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(default = "todo")]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Run>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id: String,
    pub started: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<WaitWatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub uri: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev: Option<String>,
    #[serde(default = "active")]
    pub status: String,
}

impl Artifact {
    fn check(&self) -> Result<()> {
        id_field("artifact", "Artifact.id", &self.id)?;
        non_empty("Artifact.title", &self.title)?;
        non_empty("Artifact.uri", &self.uri)?;
        non_empty("Artifact.summary", &self.summary)?;
        if !matches!(
            self.kind.as_str(),
            "file" | "url" | "pr" | "commit" | "report" | "image"
        ) {
            return Err(invalid("Invalid Artifact kind"));
        }
        for (kind, id) in [
            ("task", &self.task),
            ("job", &self.job),
            ("artifact", &self.prev),
        ] {
            if let Some(id) = id {
                id_field(kind, "Artifact reference", id)?;
            }
        }
        check_knowledge_status(Some(&self.status))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub id: String,
    pub project: String,
    pub kind: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tickets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default = "open")]
    pub status: String,
    #[serde(default = "first_report")]
    pub count: u64,
}

fn open() -> String {
    "open".into()
}

fn first_report() -> u64 {
    1
}

impl Finding {
    fn check(&self) -> Result<()> {
        id_field("finding", "Finding.id", &self.id)?;
        id_field("project", "Finding.project", &self.project)?;
        non_empty("Finding.summary", &self.summary)?;
        if !matches!(self.kind.as_str(), "issue" | "proposal") {
            return Err(invalid("Invalid Finding kind"));
        }
        if !matches!(
            self.status.as_str(),
            "open" | "triaged" | "accepted" | "deferred" | "dismissed" | "resolved"
        ) || self.count == 0
        {
            return Err(invalid("Invalid Finding status or count"));
        }
        texts("paths", &self.paths, false)?;
        texts("Finding.tickets", &self.tickets, false)?;
        for ticket in &self.tickets {
            id_field("ticket", "Finding.tickets", ticket)?;
        }
        optional_text("detail", &self.detail)?;
        optional_text("fingerprint", &self.fingerprint)?;
        optional_text("reason", &self.reason)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitWatch {
    pub kind: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(rename = "match", default, skip_serializing_if = "Option::is_none")]
    pub matcher: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Worker {
    pub fn check(&self) -> Result<()> {
        id_field("worker", "Worker.id", &self.id)?;
        non_empty("Worker.name", &self.name)
    }
}
impl Project {
    pub fn check(&self) -> Result<()> {
        id_field("project", "Project.id", &self.id)?;
        non_empty("Project.name", &self.name)?;
        for knowledge in &self.knowledges {
            knowledge.check()?;
        }
        let previous: BTreeMap<_, _> = self
            .knowledges
            .iter()
            .map(|knowledge| (knowledge.id.as_str(), knowledge.previous_id()))
            .collect();
        let mut claimed = BTreeSet::new();
        for id in previous.values().flatten() {
            if !previous.contains_key(id) {
                return Err(rule("prev must reference Knowledge in the same Project"));
            }
            if !claimed.insert(*id) {
                return Err(rule("Knowledge can have only one replacement"));
            }
        }
        let mut checked = BTreeSet::new();
        for mut id in previous.keys().copied() {
            let mut chain = BTreeSet::new();
            while !checked.contains(id) {
                if !chain.insert(id) {
                    return Err(rule("Knowledge replacement must be acyclic"));
                }
                let Some(prev) = previous[id] else {
                    break;
                };
                id = prev;
            }
            checked.extend(chain);
        }
        let mut artifact_predecessors = BTreeSet::new();
        let artifacts: BTreeMap<_, _> = self
            .artifacts
            .iter()
            .map(|artifact| (artifact.id.as_str(), artifact))
            .collect();
        for artifact in &self.artifacts {
            artifact.check()?;
            if let Some(prev) = artifact.prev.as_deref() {
                if !artifact_predecessors.insert(prev) {
                    return Err(rule("An Artifact can have only one replacement"));
                }
                let mut visited = BTreeSet::from([artifact.id.as_str()]);
                let mut next = Some(prev);
                while let Some(id) = next {
                    if !visited.insert(id) {
                        return Err(rule("Artifact replacement must be acyclic"));
                    }
                    next = artifacts
                        .get(id)
                        .ok_or_else(|| rule("prev must reference an Artifact in the same Project"))?
                        .prev
                        .as_deref();
                }
            }
        }
        for finding in &self.findings {
            finding.check()?;
            if finding.project != self.id {
                return Err(rule("Finding.project must identify the containing Project"));
            }
        }
        for task in &self.tasks {
            task.check()?;
        }
        Ok(())
    }
}
impl Knowledge {
    fn previous_id(&self) -> Option<&str> {
        self.prev.as_deref()
    }

    pub fn check(&self) -> Result<()> {
        id_field("knowledge", "Knowledge.id", &self.id)?;
        non_empty("Knowledge.content", &self.content)?;
        if let Some(prev) = self.previous_id() {
            non_empty("Knowledge.prev", prev)?;
            if prev == self.id {
                return Err(rule("Knowledge cannot replace itself"));
            }
        }
        check_knowledge_status(Some(&self.status))
    }
}
impl Task {
    pub fn check(&self) -> Result<()> {
        id_field("task", "Task.id", &self.id)?;
        non_empty("title", &self.title)?;
        texts("Task.knowledges", &self.knowledges, false)?;
        texts("criteria", &self.criteria, true)?;
        status(&self.status)?;
        optional_datetime("deadline", &self.deadline)?;
        artifact_ids("Task.artifacts", &self.artifacts)
    }
}
fn artifact_ids(field: &str, ids: &[String]) -> Result<()> {
    texts(field, ids, false)?;
    for id in ids {
        id_field("artifact", field, id)?;
    }
    Ok(())
}
impl Handoff {
    pub fn check(&self) -> Result<()> {
        non_empty("handoff.content", &self.content)?;
        optional_datetime("handoff.updated", &self.updated)
    }
}
impl Ticket {
    pub fn check(&self) -> Result<()> {
        texts("paths", &self.paths, false)?;
        texts("permissions", &self.permissions, false)?;
        optional_text("result", &self.result)?;
        id_field("ticket", "Ticket.id", &self.id)?;
        id_field("task", "task", &self.task)?;
        id_field("worker", "worker", &self.worker)?;
        non_empty("title", &self.title)?;
        texts("Ticket.knowledges", &self.knowledges, false)?;
        texts("exclusions", &self.exclusions, false)?;
        status(&self.status)?;
        texts("depends", &self.depends, false)?;
        for id in &self.depends {
            id_field("ticket", "depends", id)?;
            if *id == self.id {
                return Err(rule("Ticket dependencies must be acyclic"));
            }
        }
        for reference in &self.refs {
            id_field("ticket", "refs.ticket", &reference.ticket)?;
            optional_text("refs.kind", &reference.kind)?;
            optional_text("refs.note", &reference.note)?;
        }
        check_block(&self.status, self.block.as_deref())?;
        optional_text("reason", &self.reason)?;
        if self.status == "canceled" && self.reason.is_none() {
            return Err(rule("A canceled Ticket requires reason"));
        }
        if let Some(handoff) = &self.handoff {
            handoff.check()?;
        }
        let mut open = 0;
        for job in &self.jobs {
            if matches!(self.status.as_str(), "completed" | "canceled")
                && !matches!(job.status.as_str(), "completed" | "canceled")
            {
                return Err(rule("A terminal Ticket cannot have non-terminal Jobs"));
            }
            job.check()?;
            open += job.runs.iter().filter(|run| run.result.is_none()).count();
        }
        if open > 1 {
            return Err(rule("A Ticket may have at most one open Run"));
        }
        Ok(())
    }
}
impl Job {
    pub fn check(&self) -> Result<()> {
        texts("paths", &self.paths, false)?;
        id_field("job", "Job.id", &self.id)?;
        non_empty("title", &self.title)?;
        texts("criteria", &self.criteria, true)?;
        optional_text("instructions", &self.instructions)?;
        status(&self.status)?;
        optional_text("result", &self.result)?;
        artifact_ids("Job.evidence", &self.evidence)?;
        optional_text("resume", &self.resume)?;
        check_block(&self.status, self.block.as_deref())?;
        for run in &self.runs {
            if matches!(self.status.as_str(), "completed" | "canceled") && run.result.is_none() {
                return Err(rule("A terminal Job cannot have an open Run"));
            }
            run.check()?;
        }
        Ok(())
    }
}
impl Run {
    pub fn check(&self) -> Result<()> {
        id_field("run", "Run.id", &self.id)?;
        datetime("Run.started", &self.started)?;
        optional_datetime("Run.ended", &self.ended)?;
        optional_text("Run.result", &self.result)?;
        if self.ended.is_some() && self.result.is_none() {
            return Err(rule("A finished Run requires result"));
        }
        if let Some(wait) = &self.wait {
            wait.check()?;
        }
        Ok(())
    }
}
impl Wait {
    pub fn check(&self) -> Result<()> {
        if let Some(watch) = &self.watch {
            crate::engine::watch_kind(&watch.kind)?;
            non_empty("watch.target", &watch.target)?;
            optional_text("watch.url", &watch.url)?;
            optional_text("watch.key", &watch.key)?;
        }
        optional_text("wait.target", &self.target)?;
        optional_text("wait.condition", &self.condition)?;
        optional_datetime("wait.since", &self.since)?;
        optional_datetime("wait.timeout", &self.timeout)?;
        optional_datetime("wait.resolved", &self.resolved)
    }
}

fn parse<T: for<'de> Deserialize<'de>>(what: &str, value: &Value) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|e| fail(format!("Invalid {what}: {e}")))
}
/// Validates one stored record body against the TTJ 2.0.0 schema.
pub fn check_record(kind: &str, body: &Value) -> Result<()> {
    match kind {
        "worker" => parse::<Worker>("Worker", body)?.check(),
        "project" => parse::<Project>("Project", body)?.check(),
        "knowledge" => parse::<Knowledge>("Knowledge", body)?.check(),
        "task" => parse::<Task>("Task", body)?.check(),
        "ticket" => parse::<Ticket>("Ticket", body)?.check(),
        "job" => parse::<Job>("Job", body)?.check(),
        "run" => parse::<Run>("Run", body)?.check(),
        "artifact" => parse::<Artifact>("Artifact", body)?.check(),
        "finding" => parse::<Finding>("Finding", body)?.check(),
        _ => Err(fail("Unknown record kind")),
    }
}
pub fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("TTJ records serialize to JSON")
}

impl Document {
    pub fn read(path: impl AsRef<std::path::Path>) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|_| fail("Cannot read TTJ file"))?;
        let value = serde_json::from_str(&text).map_err(|_| fail("Invalid TTJ JSON"))?;
        Self::parse(&value)
    }
    pub fn write(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        self.validate()?;
        let text =
            serde_json::to_string_pretty(self).map_err(|_| fail("Cannot serialize TTJ file"))?;
        std::fs::write(path, format!("{text}\n")).map_err(|_| fail("Cannot write TTJ file"))
    }
    pub fn write_split(
        &self,
        directory: impl AsRef<std::path::Path>,
    ) -> Result<Vec<std::path::PathBuf>> {
        self.validate()?;
        let directory = directory.as_ref();
        std::fs::create_dir_all(directory).map_err(|_| fail("Cannot create TTJ directory"))?;
        let lock_path = directory.join(".ttjcore-export.lock");
        let lock = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .map_err(|_| fail("Split output directory is already in use"))?;
        let result = (|| {
            for entry in
                std::fs::read_dir(directory).map_err(|_| fail("Cannot inspect TTJ directory"))?
            {
                if entry
                    .map_err(|_| fail("Cannot inspect TTJ directory"))?
                    .path()
                    != lock_path
                {
                    return Err(fail("Split output directory must be empty"));
                }
            }
            let mut paths = vec![];
            for (name, document) in self.split() {
                let path = directory.join(name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|_| fail("Cannot create TTJ directory"))?;
                }
                document.write(&path)?;
                paths.push(path);
            }
            Ok(paths)
        })();
        drop(lock);
        let cleanup = std::fs::remove_file(lock_path)
            .map_err(|_| fail("Cannot release split output directory"));
        result.and_then(|paths| cleanup.map(|()| paths))
    }
    pub fn new() -> Self {
        Self {
            protocol: PROTOCOL_VERSION.into(),
            ..Self::default()
        }
    }
    /// Reads a supported TTJ document. Omitted arrays become empty arrays.
    pub fn parse(value: &Value) -> Result<Self> {
        let document: Self = parse("TTJ document", value)?;
        document.validate()?;
        Ok(document)
    }
    pub fn to_value(&self) -> Value {
        to_value(self)
    }
    /// Checks every record and the references that can be resolved inside this document.
    pub fn validate(&self) -> Result<()> {
        if supported_protocol(&self.protocol).is_none() {
            return Err(fail("Unsupported TTJ document protocol"));
        }
        let mut ids = BTreeSet::new();
        let mut unique = |id: &str| {
            if ids.insert(id.to_owned()) {
                Ok(())
            } else {
                Err(fail(format!("Duplicate ID {id}")))
            }
        };
        let mut workers = BTreeMap::new();
        for worker in &self.workers {
            worker.check()?;
            unique(&worker.id)?;
            workers.insert(worker.id.as_str(), worker);
        }
        let mut tasks = BTreeSet::new();
        if let Some(project) = &self.project {
            project.check()?;
            unique(&project.id)?;
            for knowledge in &project.knowledges {
                unique(&knowledge.id)?;
            }
            let artifacts: BTreeSet<_> = project
                .artifacts
                .iter()
                .map(|artifact| artifact.id.as_str())
                .collect();
            for id in project
                .artifacts
                .iter()
                .map(|artifact| &artifact.id)
                .chain(project.findings.iter().map(|finding| &finding.id))
            {
                unique(id)?;
            }
            for id in project.tasks.iter().flat_map(|task| &task.artifacts).chain(
                self.tickets
                    .iter()
                    .flat_map(|ticket| &ticket.jobs)
                    .flat_map(|job| &job.evidence),
            ) {
                if !artifacts.contains(id.as_str()) {
                    return Err(rule("Artifact references must belong to this Project"));
                }
            }
            for task in &project.tasks {
                unique(&task.id)?;
                tasks.insert(task.id.as_str());
            }
            for references in project
                .tasks
                .iter()
                .map(|task| &task.knowledges)
                .chain(self.tickets.iter().map(|ticket| &ticket.knowledges))
            {
                for id in references {
                    if !project
                        .knowledges
                        .iter()
                        .any(|knowledge| knowledge.id == *id)
                    {
                        return Err(rule("knowledges must reference Knowledge in this Project"));
                    }
                }
            }
        }
        for ticket in &self.tickets {
            ticket.check()?;
            unique(&ticket.id)?;
            for job in &ticket.jobs {
                unique(&job.id)?;
                for run in &job.runs {
                    unique(&run.id)?;
                }
            }
            if self.project.is_some() && !tasks.contains(ticket.task.as_str()) {
                return Err(rule(format!(
                    "Ticket {} references a Task outside this Project",
                    ticket.id
                )));
            }
            if !workers.is_empty() && !workers.contains_key(ticket.worker.as_str()) {
                return Err(rule("Ticket references an unknown Worker"));
            }
        }
        let depends: BTreeMap<_, _> = self
            .tickets
            .iter()
            .map(|ticket| {
                let mut edges = vec![];
                if !matches!(ticket.status.as_str(), "completed" | "canceled") {
                    edges.extend(ticket.depends.iter().map(String::as_str));
                    for job in ticket
                        .jobs
                        .iter()
                        .filter(|job| !matches!(job.status.as_str(), "completed" | "canceled"))
                    {
                        for run in &job.runs {
                            if let Some(wait) = &run.wait
                                && wait.resolved.is_none()
                                && let Some(target) =
                                    wait.target.as_deref().filter(|id| is_id_of("ticket", id))
                            {
                                edges.push(target);
                            }
                        }
                    }
                }
                (ticket.id.as_str(), edges)
            })
            .collect();
        for ticket in &self.tickets {
            let mut queue: Vec<&str> = depends[&ticket.id.as_str()].clone();
            let mut seen = BTreeSet::new();
            while let Some(id) = queue.pop() {
                if id == ticket.id {
                    return Err(rule("Ticket dependencies must be acyclic"));
                }
                if seen.insert(id)
                    && let Some(next) = depends.get(id)
                {
                    queue.extend(next.iter().copied());
                }
            }
        }
        Ok(())
    }
    /// Combines a Task file and Ticket files (or any documents sharing the root schema).
    pub fn merge(documents: impl IntoIterator<Item = Document>) -> Result<Self> {
        let mut merged = Self::new();
        for document in documents {
            if supported_protocol(&document.protocol).is_none() {
                return Err(fail("Unsupported TTJ document protocol"));
            }
            for worker in document.workers {
                match merged.workers.iter().find(|w| w.id == worker.id) {
                    Some(existing) if *existing != worker => {
                        return Err(fail(format!("Worker {} differs between files", worker.id)));
                    }
                    Some(_) => {}
                    None => merged.workers.push(worker),
                }
            }
            if let Some(project) = document.project {
                match &merged.project {
                    Some(existing) if *existing != project => {
                        return Err(fail("Only one Project may be merged"));
                    }
                    _ => merged.project = Some(project),
                }
            }
            merged.tickets.extend(document.tickets);
        }
        merged.validate()?;
        Ok(merged)
    }
    /// Splits into a Task file (`project.json`) and one file per Ticket (`tickets/<id>.json`).
    pub fn split(&self) -> Vec<(String, Document)> {
        let mut files = vec![];
        if self.project.is_some() || !self.workers.is_empty() || self.tickets.is_empty() {
            files.push((
                "project.json".to_owned(),
                Document {
                    protocol: self.protocol.clone(),
                    workers: self.workers.clone(),
                    project: self.project.clone(),
                    tickets: vec![],
                },
            ));
        }
        for ticket in &self.tickets {
            files.push((
                format!("tickets/{}.json", ticket.id),
                Document {
                    protocol: self.protocol.clone(),
                    tickets: vec![ticket.clone()],
                    ..Document::default()
                },
            ));
        }
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_follow_the_ttj_2_0_0_pattern() {
        for id in [
            "pj-a1b2c3d4-1",
            "tsk-e5f6a7-12",
            "tkt-C9d0E1f2-3",
            "job-1a2b3c4d-10",
            "run-5e6f7a8b-1",
            "wkr-7c8d9e0f2",
        ] {
            assert!(is_id(id), "{id}");
        }
        for id in [
            "pj-a1b2c3d4",
            "pj-a1b2c3d4-0",
            "pj-a1b2c3d4-01",
            "pj-a1b2c3d-1",
            "pj-a1b2c3d4e-1",
            "pj-a1b2-c3d4-1",
            "prj-a1b2c3d4-1",
            "tsk-12abcd00",
            "550e8400-e29b-41d4-a716-446655440000",
        ] {
            assert!(!is_id(id), "{id}");
        }
        assert!(is_id_of("ticket", "tkt-abcdef-1"));
        assert!(!is_id_of("job", "tkt-abcdef-1"));
        assert!(is_id_of("worker", "wkr-01234abcd"));
        assert!(!is_id_of("worker", "wkr-abcdef-10"));
        assert!(!is_id_of("session", "ssn-wkr-01234abcd-1"));
    }

    fn combined() -> Value {
        json!({
            "protocol": PROTOCOL_VERSION,
            "workers": [{"id": "wkr-7c8d9e0f1", "name": "Alpha"}],

            "project": {"id": "pj-a1b2c3d4-1", "name": "勉強会の運営", "tasks": [{
                "id": "tsk-e5f6a7b8-1", "title": "勉強会の案内を用意する",
                "criteria": ["日時・会場・申込方法が正しい案内文が確定している"]} ]},
            "tickets": [{
                "id": "tkt-c9d0e1f2-1", "task": "tsk-e5f6a7b8-1",
                "worker": "wkr-7c8d9e0f1",
                "title": "案内文の初稿を作成し確認準備を整える",
                "handoff": {"content":"Draft is ready to review"},
                "exclusions": ["参加者への案内メールの本送信は行わない"],
                "refs": [{"ticket": "tkt-c9d0e1f2-9", "kind": "related"}],
                "jobs": [{"id": "job-1a2b3c4d-1", "title": "必要事項を揃えた案内文を作る",
                    "criteria": ["ドラフトが保存されている"], "status": "doing",
                    "runs": [{"id": "run-5e6f7a8b-1", "started": "2026-01-01T01:00:00Z",
                        "wait": {"target": "external", "since": "2026-01-01T01:04:30Z"}}]},
                    {"id": "job-1a2b3c4d-2", "title": "点検する", "criteria": ["一致している"]}]
            }]
        })
    }

    #[test]
    fn documents_round_trip_and_omit_empty_collections() {
        let document = Document::parse(&combined()).unwrap();
        assert_eq!(document.tickets[0].status, "todo");
        assert_eq!(document.project.as_ref().unwrap().tasks[0].status, "todo");
        assert!(document.project.as_ref().unwrap().knowledges.is_empty());
        let value = document.to_value();
        assert!(value["project"].get("knowledges").is_none());
        assert!(value["tickets"][0]["jobs"][1].get("runs").is_none());
        assert!(value["tickets"][0].get("depends").is_none());
        assert_eq!(Document::parse(&value).unwrap(), document);
        let keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        for key in keys {
            assert!(["protocol", "workers", "project", "tickets"].contains(&key.as_str()));
        }
    }

    #[test]
    fn split_and_merge_preserve_the_single_root_schema() {
        let document = Document::parse(&combined()).unwrap();
        let files = document.split();
        assert_eq!(files[0].0, "project.json");
        assert!(files[0].1.tickets.is_empty());
        assert_eq!(files[1].0, "tickets/tkt-c9d0e1f2-1.json");
        let ticket_file = files[1].1.to_value();
        assert!(ticket_file.get("project").is_none());
        assert!(ticket_file.get("workers").is_none());
        assert_eq!(ticket_file["tickets"][0]["task"], "tsk-e5f6a7b8-1");
        let parsed = files
            .iter()
            .map(|(_, file)| Document::parse(&file.to_value()).unwrap());
        assert_eq!(Document::merge(parsed).unwrap(), document);
        let mut duplicate = files[1].1.clone();
        duplicate.tickets.extend(files[1].1.tickets.clone());
        assert!(Document::merge([duplicate]).is_err());
    }

    #[test]
    fn retired_and_misplaced_fields_are_rejected() {
        let mut cases = vec![];
        let mut projects = combined();
        projects["projects"] = json!([projects["project"].take()]);
        projects.as_object_mut().unwrap().remove("project");
        cases.push(projects);
        let mut old = combined();
        old["protocol"] = json!("TTJ/1.0.0");
        cases.push(old);
        for (path, key, value) in [
            ("/tickets/0", "assignee", json!(["a"])),
            ("/tickets/0", "handoffs", json!(["a"])),
            ("/tickets/0", "claims", json!([])),
            ("/tickets/0/jobs/0", "exclusions", json!(["a"])),
            ("/tickets/0/jobs/0/runs/0", "job", json!("job-1a2b3c4d-1")),
            ("/tickets/0/jobs/0/runs/0", "activity", json!({})),
            ("/tickets/0/jobs/0/runs/0", "generation", json!(1)),
            ("/project/tasks/0", "tickets", json!([])),
            ("/project/tasks/0", "project", json!("pj-a1b2c3d4-1")),
        ] {
            let mut document = combined();
            document.pointer_mut(path).unwrap()[key] = value;
            cases.push(document);
        }
        for value in cases {
            assert!(Document::parse(&value).is_err());
        }
    }
}
