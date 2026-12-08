use super::{Engine, view, view_with_body};
use crate::rule;
use crate::{Result, entity::record, invalid};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

use super::{strings, text};

pub(crate) const ICON_KEYS: &[&str] = &[
    "plan", "code", "test", "review", "fix", "docs", "ops", "wait", "check", "release",
];

pub fn infer_icon_key(title: &str) -> &'static str {
    let title = title.to_lowercase();
    let words: BTreeSet<_> = title.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    for (key, cues, japanese) in [
        (
            "release",
            &["release", "publish"][..],
            &["公開", "リリース"][..],
        ),
        ("review", &["review", "audit"], &["レビュー"]),
        ("test", &["test", "tests", "testing"], &["テスト"]),
        ("fix", &["fix", "repair", "debug", "bug"], &["修正"]),
        ("docs", &["docs", "documentation", "readme"], &["文書"]),
        (
            "ops",
            &["ops", "deploy", "migrate", "build"],
            &["運用", "デプロイ"],
        ),
        ("wait", &["wait", "monitor"], &["待機", "監視"]),
        ("plan", &["plan", "design", "spec"], &["計画", "設計"]),
        (
            "check",
            &["check", "verify", "validate", "inspect"],
            &["確認", "検証"],
        ),
        ("code", &["code", "implement", "refactor", "add"], &["実装"]),
    ] {
        if cues.iter().any(|word| words.contains(word))
            || japanese.iter().any(|word| title.contains(word))
        {
            return key;
        }
    }
    "code"
}

fn fields(body: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .filter_map(|key| body.get(*key).map(|value| (key.to_string(), value.clone())))
            .collect(),
    )
}

pub(crate) fn history_view(row: &record::Model) -> Value {
    let mut record = fields(
        &row.body,
        &[
            "id", "name", "title", "summary", "status", "started", "ended", "depends", "block",
            "prev", "count",
        ],
    );
    if row.kind == "knowledge" {
        record["content"] = row.body["content"].clone();
    }
    json!({"kind":row.kind,"record":record,
        "revision":row.revision,"deleted":row.deleted,"active":row.active})
}

pub(super) fn job_brief(row: &record::Model) -> Value {
    let mut record = fields(&row.body, &["id", "title", "status"]);
    if let Some(block) = row.body["block"].as_str() {
        record["block"] = json!(block);
    }
    record
}

pub(crate) fn summary_view(row: &record::Model) -> Value {
    let body = match row.kind.as_str() {
        "project" => fields(&row.body, &["id", "name", "status", "started", "ended"]),
        "task" => fields(
            &row.body,
            &["id", "title", "status", "deadline", "artifacts"],
        ),
        "ticket" => fields(
            &row.body,
            &["id", "title", "status", "task", "worker", "block"],
        ),
        "job" => job_brief(row),
        "run" => fields(&row.body, &["id", "started", "ended"]),
        "knowledge" => {
            let mut summary = fields(&row.body, &["id", "status"]);
            summary["summary"] = json!(one_line(&row.body["content"], 160));
            summary
        }
        _ => row.body.clone(),
    };
    view_with_body(row, &body)
}

pub(crate) fn one_line(value: &Value, length: usize) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(length)
        .collect()
}

pub(crate) fn optional_string(p: &Value, key: &str) -> Result<Option<String>> {
    p.get(key).map(|_| text(p, key)).transpose()
}

pub(crate) fn normalize_path(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|previous| *previous != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    format!(
        "{}{}",
        if path.starts_with('/') { "/" } else { "" },
        parts.join("/")
    )
}

pub(crate) fn watch_kind(kind: &str) -> Result<()> {
    if !matches!(
        kind,
        "github_pr" | "github_issue" | "github_ci" | "file" | "shell"
    ) {
        return Err(invalid("Invalid watch kind"));
    }
    Ok(())
}

pub(crate) fn finding_key(
    p: &Value,
    kind: &str,
    summary: &str,
) -> Result<(BTreeSet<String>, String)> {
    let mut paths = BTreeSet::new();
    if let Some(values) = p.get("paths") {
        for value in values
            .as_array()
            .ok_or_else(|| invalid("paths must be an array"))?
        {
            let path = value
                .as_str()
                .filter(|path| !path.trim().is_empty())
                .ok_or_else(|| invalid("paths must contain non-empty strings"))?;
            let normalized = normalize_path(path);
            if !normalized.is_empty() {
                paths.insert(normalized);
            }
        }
    }
    let fingerprint = optional_string(p, "fingerprint")?.unwrap_or_else(|| {
        let normalized = summary
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        format!(
            "{:x}",
            Sha256::digest(json!([kind, paths, normalized]).to_string())
        )
    });
    Ok((paths, fingerprint))
}

pub(crate) fn icon_id(project: Option<&str>, key: &str) -> String {
    format!(
        "icon-{:x}",
        Sha256::digest(json!([project, key]).to_string())
    )
}

fn merge_tickets(body: &mut Value, tickets: Vec<String>) {
    if tickets.is_empty() {
        return;
    }
    let mut merged = body["tickets"].as_array().cloned().unwrap_or_default();
    for ticket in tickets {
        let ticket = json!(ticket);
        if !merged.contains(&ticket) {
            merged.push(ticket);
        }
    }
    body["tickets"] = json!(merged);
}

impl Engine {
    fn project_param(&self, p: &Value) -> Result<Option<String>> {
        let project = optional_string(p, "project")?;
        if let Some(id) = &project
            && self.get(id)?.kind != "project"
        {
            return Err(invalid("project must identify a Project"));
        }
        Ok(project)
    }

    pub(super) fn scoped_work(&self, id: &str, kind: &str, project: &str) -> Result<record::Model> {
        let row = self.get(id)?;
        if row.kind != kind || self.project(&row)? != project {
            return Err(invalid(format!(
                "Expected a {kind} in the specified Project"
            )));
        }
        Ok(row)
    }

    pub(super) fn report_finding(&mut self, p: &Value) -> Result<Value> {
        let project = self
            .project_param(p)?
            .ok_or_else(|| invalid("project is required"))?;
        let kind = text(p, "kind")?;
        if !matches!(kind.as_str(), "issue" | "proposal") {
            return Err(invalid("kind must be issue or proposal"));
        }
        let summary = text(p, "summary")?;
        let detail = optional_string(p, "detail")?;
        Self::allowed(
            p,
            &[
                "actor",
                "project",
                "kind",
                "summary",
                "detail",
                "tickets",
                "paths",
                "fingerprint",
                "reason",
                "operation",
            ],
        )?;
        let tickets = strings(p, "tickets", false)?;
        for id in &tickets {
            self.scoped_work(id, "ticket", &project)?;
        }
        let (paths, fingerprint) = finding_key(p, &kind, &summary)?;
        if let Some(mut row) = self
            .rows
            .values()
            .find(|row| {
                row.kind == "finding"
                    && !row.deleted
                    && row.parent.as_deref() == Some(&project)
                    && row.body["fingerprint"] == fingerprint
            })
            .cloned()
        {
            let count = row.body["count"]
                .as_u64()
                .unwrap_or(1)
                .checked_add(1)
                .ok_or_else(|| rule("Finding count is too large"))?;
            row.body["count"] = json!(count);
            merge_tickets(&mut row.body, tickets);
            let id = row.id.clone();
            self.save(row, "finding.reported")?;
            return Ok(json!({"duplicate":true,"finding":view(&self.get(&id)?)}));
        }
        let id = format!("fnd-{}", uuid::Uuid::new_v4());
        let mut body = json!({"id":id,"project":project,"kind":kind,"summary":summary,
            "status":"open","paths":paths,"fingerprint":fingerprint,"count":1});
        if let Some(detail) = detail {
            body["detail"] = json!(detail);
        }
        merge_tickets(&mut body, tickets);
        Self::validate("finding", &body)?;
        self.insert("finding", Some(project), body, json!({}))?;
        Ok(json!({"duplicate":false,"finding":view(&self.get(&id)?)}))
    }

    pub(super) fn triage_finding(&mut self, p: &Value) -> Result<Value> {
        let mut row = self.expect(p)?;
        if row.kind != "finding" {
            return Err(invalid("id must identify a Finding"));
        }
        let status = text(p, "status")?;
        if !matches!(
            status.as_str(),
            "open" | "triaged" | "accepted" | "deferred" | "dismissed" | "resolved"
        ) {
            return Err(invalid("Invalid Finding status"));
        }
        Self::allowed(
            p,
            &[
                "actor",
                "id",
                "revision",
                "status",
                "reason",
                "tickets",
                "operation",
            ],
        )?;
        let tickets = strings(p, "tickets", false)?;
        for id in &tickets {
            self.scoped_work(id, "ticket", row.parent.as_deref().unwrap())?;
        }
        merge_tickets(&mut row.body, tickets);
        if let Some(reason) = optional_string(p, "reason")? {
            row.body["reason"] = json!(reason);
        }
        row.body["status"] = json!(status);
        let id = row.id.clone();
        self.save(row, "status.changed")?;
        Ok(view(&self.get(&id)?))
    }

    pub(super) fn change_icon(&mut self, method: &str, p: &Value) -> Result<Value> {
        let project = self.project_param(p)?;
        let key = text(p, "key")?;
        if ICON_KEYS.contains(&key.as_str())
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(invalid(
                "Use a custom alphanumeric icon key with optional hyphens or underscores",
            ));
        }
        let id = icon_id(project.as_deref(), &key);
        if method == "icons.delete" {
            let mut row = self.get(&id)?;
            row.deleted = true;
            self.save(row, "record.deleted")?;
            return Ok(json!({"key":key,"project":project,"deleted":true}));
        }
        let mut body = json!({"key":key,"label":text(p,"label")?,"project":project});
        if let Some(asset) = optional_string(p, "asset")? {
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            let safe = asset.strip_prefix("https://").is_some_and(|url| {
                !url.is_empty() && !url.chars().any(|c| c.is_whitespace() || c.is_control())
            }) || ["png", "jpeg", "gif", "webp"].iter().any(|kind| {
                asset
                    .strip_prefix(&format!("data:image/{kind};base64,"))
                    .is_some_and(|data| !data.is_empty() && STANDARD.decode(data).is_ok())
            });
            if !safe {
                return Err(invalid(
                    "asset must be an HTTPS URL or base64 raster image data URL",
                ));
            }
            body["asset"] = json!(asset);
        }
        if let Some(mut row) = self.rows.get(&id).cloned() {
            row.deleted = false;
            row.body = body.clone();
            row.body["id"] = json!(id);
            self.save(row, "record.updated")?;
        } else {
            let mut record = body.clone();
            record["id"] = json!(id);
            self.insert("icon", project, record, json!({}))?;
        }
        Ok(body)
    }

    pub(super) fn change_watch(&mut self, method: &str, p: &Value) -> Result<Value> {
        if method == "watch.clear" {
            let mut row = self.get(&text(p, "id")?)?;
            if row.kind != "watch" {
                return Err(invalid("id must identify a declared Watch"));
            }
            row.body["status"] = json!("closed");
            let body = row.body.clone();
            self.save(row, "status.changed")?;
            return Ok(body);
        }
        Self::allowed(
            p,
            &[
                "actor",
                "project",
                "kind",
                "target",
                "id",
                "url",
                "title",
                "ticket",
                "job",
                "condition",
                "status",
                "meta",
                "operation",
            ],
        )?;
        let project = self
            .project_param(p)?
            .ok_or_else(|| invalid("project is required"))?;
        let kind = text(p, "kind")?;
        watch_kind(&kind)?;
        let target = text(p, "target")?;
        let id =
            optional_string(p, "id")?.unwrap_or_else(|| format!("watch-{}", uuid::Uuid::new_v4()));
        if self.reserved_ids.contains(&id) && !self.rows.contains_key(&id) {
            return Err(crate::conflict());
        }
        if !id.starts_with("watch-") || id.len() == "watch-".len() {
            return Err(invalid("Watch id must begin with watch-"));
        }
        let previous = self.rows.get(&id);
        if previous.is_some_and(|row| {
            row.kind != "watch" || row.deleted || row.parent.as_deref() != Some(&project)
        }) {
            return Err(invalid("Watch id is unavailable in this Project"));
        }
        let mut body = previous.map_or_else(
            || json!({"id":id,"project":project,"status":"active"}),
            |row| row.body.clone(),
        );
        body["kind"] = json!(kind);
        body["target"] = json!(target);
        for key in ["url", "title", "ticket", "job", "condition", "status"] {
            match p.get(key) {
                Some(Value::Null) if key != "status" => {
                    body.as_object_mut().unwrap().remove(key);
                }
                Some(_) => body[key] = json!(text(p, key)?),
                None => {}
            }
        }
        if !matches!(
            body["status"].as_str(),
            Some("active" | "triggered" | "paused" | "closed")
        ) {
            return Err(invalid("Invalid Watch status"));
        }
        if let Some(job) = body["job"].as_str() {
            let row = self.scoped_work(job, "job", &project)?;
            if body["ticket"]
                .as_str()
                .is_some_and(|ticket| row.parent.as_deref() != Some(ticket))
            {
                return Err(invalid("Watch Job must belong to its Ticket"));
            }
            body["ticket"] = json!(row.parent);
        }
        if let Some(ticket) = body["ticket"].as_str() {
            self.scoped_work(ticket, "ticket", &project)?;
        }
        if let Some(meta) = p.get("meta") {
            if !meta.is_object() && !meta.is_null() {
                return Err(invalid("meta must be an object"));
            }
            body["meta"] = meta.clone();
        }
        if let Some(mut row) = previous.cloned() {
            row.body = body.clone();
            self.save(row, "record.updated")?;
        } else {
            self.insert("watch", Some(project), body.clone(), json!({}))?;
        }
        Ok(body)
    }
}
