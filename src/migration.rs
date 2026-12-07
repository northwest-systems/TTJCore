use crate::{
    PROTOCOL_VERSION, Result, document,
    entity::{history, meta, record},
    invalid, rule,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, DatabaseTransaction,
    EntityTrait, QueryFilter, TransactionTrait, sea_query::Expr,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) const SOURCE_PROTOCOL: &str = "TTJ/1.2.0";

/// Upgrade the persisted schema atomically. Old wire requests are rejected by the server.
pub(crate) async fn prepare(db: &DatabaseConnection) -> Result<(DatabaseTransaction, bool)> {
    let transaction = db.begin().await?;
    match prepare_in_tx(&transaction).await {
        Ok(migrated) => Ok((transaction, migrated)),
        Err(error) => {
            let _ = transaction.rollback().await;
            Err(error)
        }
    }
}

async fn prepare_in_tx(transaction: &DatabaseTransaction) -> Result<bool> {
    let updated = meta::Entity::update_many()
        .col_expr(meta::Column::Protocol, Expr::value(PROTOCOL_VERSION))
        .filter(meta::Column::Id.eq(1))
        .filter(meta::Column::Protocol.eq(SOURCE_PROTOCOL))
        .exec(transaction)
        .await?;
    if updated.rows_affected == 0 {
        return Ok(false);
    }

    // TTJ 1.1.0 -> 1.2.0 left soft-deleted session records in ttj_records;
    // remove them while preserving ttj_history audit entries.
    record::Entity::delete_many()
        .filter(record::Column::Kind.eq("session"))
        .exec(transaction)
        .await?;

    let mut rows: BTreeMap<_, _> = record::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.id.clone(), row))
        .collect();
    let knowledge_ids: BTreeMap<_, _> = rows
        .values()
        .filter(|row| row.kind == "knowledge" && !document::is_id_of("knowledge", &row.id))
        .map(|row| (row.id.clone(), fresh_id("knw")))
        .collect();
    let worker_ids: BTreeMap<_, _> = rows
        .values()
        .filter(|row| row.kind == "worker" && !document::is_id_of("worker", &row.id))
        .map(|row| {
            let series = uuid::Uuid::new_v4().simple().to_string();
            (row.id.clone(), format!("wkr-{}", &series[..9]))
        })
        .collect();
    let mut assets = Vec::new();
    let mut handoffs = Vec::new();
    let mut resumes = Vec::new();
    let mut ticket_artifacts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in rows.values() {
        if row.kind == "task" {
            for handoff in row.body["handoffs"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(row.body.get("handoff").filter(|value| value.is_object()))
            {
                let recipient = [
                    "received_by_ticket_id",
                    "target_ticket_id",
                    "current_ticket_id",
                ]
                .iter()
                .find_map(|key| handoff[*key].as_str());
                if let Some(ticket) = recipient {
                    let content = ["context", "stop_position"]
                        .iter()
                        .filter_map(|key| handoff[*key].as_str())
                        .chain(["blockers", "notes"].iter().flat_map(|key| {
                            handoff[*key]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                        }))
                        .filter(|line| !line.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !content.is_empty() {
                        let mut value = json!({"content":content});
                        if let Some(updated) = handoff["updated"].as_str() {
                            value["updated"] = json!(updated);
                        }
                        handoffs.push((ticket.to_owned(), value));
                    }
                }
            }
        }
        let (ticket, job) = match row.kind.as_str() {
            "ticket" => (row, None),
            "job" => (
                rows.get(row.parent.as_deref().unwrap_or(""))
                    .ok_or_else(|| rule("Job has no Ticket"))?,
                Some(row.id.as_str()),
            ),
            "run" => {
                if let Some(resume) = row.body["wait"]["resume_point"].as_str()
                    && let Some(job) = &row.parent
                {
                    resumes.push((job.clone(), resume.to_owned()));
                }
                continue;
            }
            _ => continue,
        };
        let Some(entries) = row.body["artifacts"]
            .as_array()
            .filter(|items| !items.is_empty())
        else {
            continue;
        };
        let task = rows
            .get(ticket.parent.as_deref().unwrap_or(""))
            .ok_or_else(|| rule("Ticket has no Task"))?;
        let project = task
            .parent
            .as_ref()
            .ok_or_else(|| rule("Task has no Project"))?;
        for entry in entries {
            let uri = entry
                .as_str()
                .or_else(|| entry["uri"].as_str())
                .ok_or_else(|| invalid("Stored Artifact has no URI"))?;
            let id = fresh_id("art");
            let title = entry["label"].as_str().unwrap_or(uri);
            let kind = entry["kind"]
                .as_str()
                .filter(|kind| {
                    matches!(*kind, "file" | "url" | "pr" | "commit" | "report" | "image")
                })
                .unwrap_or(
                    if uri.starts_with("https://") || uri.starts_with("http://") {
                        "url"
                    } else {
                        "file"
                    },
                );
            let mut body = json!({"id":id,"title":title,"kind":kind,"uri":uri,"summary":title,"task":task.id,"status":"active"});
            if let Some(job) = job {
                body["job"] = json!(job);
            } else {
                ticket_artifacts
                    .entry(task.id.clone())
                    .or_default()
                    .push(id.clone());
            }
            assets.push((id, project.clone(), job.map(str::to_owned), body));
        }
    }

    for row in rows.values_mut() {
        translate_body(&row.kind, &mut row.body, &row.flags, &knowledge_ids)?;
        if row.kind == "worker"
            && let Some(id) = worker_ids.get(&row.id)
        {
            row.body["id"] = json!(id);
        }
        if row.kind == "ticket"
            && let Some(id) = row.body["worker"]
                .as_str()
                .and_then(|id| worker_ids.get(id))
        {
            row.body["worker"] = json!(id);
        }
        if let Some(ids) = ticket_artifacts.remove(&row.id) {
            row.body["artifacts"] = json!(ids);
        }
        if let Some(flags) = row.flags.as_object_mut() {
            flags.remove("block_kind");
            flags.remove("block_question");
            if flags.get("blocked") == Some(&json!(true)) && row.body["block"].is_string() {
                flags.insert("block".into(), row.body["block"].clone());
            }
        }
    }
    for (ticket, handoff) in handoffs {
        if let Some(row) = rows.get_mut(&ticket)
            && row.kind == "ticket"
            && !crate::engine::terminal(&row.body)
        {
            row.body["handoff"] = handoff;
        }
    }
    for (job, resume) in resumes {
        if let Some(row) = rows.get_mut(&job)
            && row.body.get("resume").is_none()
        {
            row.body["resume"] = json!(resume);
        }
    }
    for (id, project, job, body) in assets {
        if let Some(job) = job
            && let Some(row) = rows.get_mut(&job)
        {
            let evidence = row
                .body
                .as_object_mut()
                .unwrap()
                .entry("evidence")
                .or_insert_with(|| json!([]));
            evidence.as_array_mut().unwrap().push(json!(id));
        }
        record::ActiveModel {
            id: Set(id),
            kind: Set("artifact".into()),
            parent: Set(Some(project)),
            body: Set(body),
            revision: Set(1),
            started: Set(false),
            deleted: Set(false),
            active: Set(false),
            flags: Set(json!({})),
        }
        .insert(transaction)
        .await?;
    }
    for row in rows.values() {
        if !matches!(row.kind.as_str(), "watch" | "icon") {
            document::check_record(&row.kind, &row.body).map_err(|error| {
                if error.message == "Unknown record kind" {
                    rule(format!(
                        "Cannot migrate {} (kind '{}'): Unknown record kind. Back up the database and remove or repair unsupported rows in ttj_records before retrying migrate",
                        row.id, row.kind
                    ))
                } else {
                    rule(format!(
                        "Cannot migrate {} (kind '{}'): {}",
                        row.id, row.kind, error.message
                    ))
                }
            })?;
        }
        let mut update = record::Entity::update_many()
            .col_expr(record::Column::Body, Expr::value(row.body.clone()))
            .col_expr(record::Column::Flags, Expr::value(row.flags.clone()))
            .filter(record::Column::Id.eq(&row.id));
        if let Some(id) = knowledge_ids
            .get(&row.id)
            .or_else(|| worker_ids.get(&row.id))
        {
            update = update.col_expr(record::Column::Id, Expr::value(id.clone()));
            history::Entity::update_many()
                .col_expr(history::Column::Target, Expr::value(id.clone()))
                .filter(history::Column::Target.eq(&row.id))
                .exec(transaction)
                .await?;
        }
        update.exec(transaction).await?;
    }
    Ok(true)
}

fn fresh_id(prefix: &str) -> String {
    let series = uuid::Uuid::new_v4().simple().to_string();
    format!("{prefix}-{}-1", &series[..8])
}

fn rename(value: &mut Value, before: &str, after: &str) {
    if let Some(fields) = value.as_object_mut()
        && let Some(field) = fields.remove(before)
    {
        fields.entry(after).or_insert(field);
    }
}

fn remove(value: &mut Value, keys: &[&str]) {
    if let Some(fields) = value.as_object_mut() {
        for key in keys {
            fields.remove(*key);
        }
    }
}

fn translate_body(
    kind: &str,
    body: &mut Value,
    flags: &Value,
    knowledge_ids: &BTreeMap<String, String>,
) -> Result<()> {
    rename(body, "scope_paths", "paths");
    match kind {
        "ticket" => {
            for (before, after) in [
                ("task_id", "task"),
                ("worker_id", "worker"),
                ("cancel_reason", "reason"),
                ("jobs_appended", "appended"),
            ] {
                rename(body, before, after);
            }
            if let Some(refs) = body.get_mut("refs").and_then(Value::as_array_mut) {
                for reference in refs {
                    rename(reference, "ticket_id", "ticket");
                }
            }
            remove(body, &["resume", "artifacts"]);
        }
        "task" => remove(body, &["resume", "handoff", "handoffs"]),
        "job" => remove(body, &["run", "artifacts"]),
        "knowledge" => {
            rename(body, "prev_id", "prev");
            rename(body, "supersedes", "prev");
            if matches!(body["status"].as_str(), Some("supersed" | "superseded")) {
                body["status"] = json!("replaced");
            }
            for field in ["id", "prev"] {
                if let Some(id) = body[field].as_str().and_then(|id| knowledge_ids.get(id)) {
                    body[field] = json!(id);
                }
            }
        }
        "run" => {
            if let Some(wait) = body.get_mut("wait") {
                remove(wait, &["resume_point"]);
                if let Some(watch) = wait.get_mut("watch") {
                    rename(watch, "dedup_key", "key");
                }
            }
        }
        "watch" => {
            rename(body, "ticket_id", "ticket");
            rename(body, "job_id", "job");
        }
        "finding" => {
            rename(body, "seen_count", "count");
            rename(body, "disposition_reason", "reason");
            let mut tickets = Vec::new();
            for field in [
                "source_ticket_id",
                "first_ticket_id",
                "last_seen_ticket_id",
                "last_ticket_id",
                "linked_ticket_id",
            ] {
                if let Some(id) = body[field].as_str()
                    && !tickets.iter().any(|ticket| ticket == id)
                {
                    tickets.push(id.to_owned());
                }
            }
            if !tickets.is_empty() {
                body["tickets"] = json!(tickets);
            }
            remove(
                body,
                &[
                    "source_ticket_id",
                    "first_ticket_id",
                    "last_seen_ticket_id",
                    "last_ticket_id",
                    "linked_ticket_id",
                    "first_seen_at",
                    "last_seen_at",
                ],
            );
        }
        _ => {}
    }
    if matches!(kind, "ticket" | "job") && body["status"] == "blocked" && body["block"].is_null() {
        body["block"] = json!(flags["block_kind"].as_str().unwrap_or("dependency"));
    }
    if let Some(ids) = body.get_mut("knowledges").and_then(Value::as_array_mut) {
        for value in ids {
            if let Some(id) = value.as_str().and_then(|id| knowledge_ids.get(id)) {
                *value = json!(id);
            }
        }
    }
    Ok(())
}

pub(crate) async fn ensure_read_indexes(db: &DatabaseConnection) -> Result<()> {
    use crate::entity::{active_task_status, json_text, physical_task_predicate};
    use sea_orm::ConnectionTrait;

    let backend = db.get_database_backend();
    for statement in [
        "CREATE INDEX IF NOT EXISTS ttj_records_kind_parent_deleted_id ON ttj_records (kind, parent, deleted, id)".into(),
        "CREATE INDEX IF NOT EXISTS ttj_records_kind_deleted_id ON ttj_records (kind, deleted, id)".into(),
        "CREATE INDEX IF NOT EXISTS ttj_history_project_id ON ttj_history (project, id)".into(),
        "CREATE INDEX IF NOT EXISTS ttj_history_target_id ON ttj_history (target, id)".into(),
        format!("CREATE INDEX IF NOT EXISTS ttj_records_kind_parent_status ON ttj_records (kind, parent, deleted, {}, id)", json_text(backend, "body", "status")),
        format!("CREATE INDEX IF NOT EXISTS ttj_records_finding_fingerprint ON ttj_records (kind, parent, deleted, {})", json_text(backend, "body", "fingerprint")),
        format!("CREATE INDEX IF NOT EXISTS ttj_records_run_order ON ttj_records (kind, parent, deleted, (COALESCE(CAST({} AS BIGINT), 0)), id)", json_text(backend, "flags", "order")),
        format!("CREATE INDEX IF NOT EXISTS ttj_records_active_tasks ON ttj_records (kind, parent, deleted, ({}), id)", active_task_status(backend)),
        format!("CREATE INDEX IF NOT EXISTS ttj_history_physical_tasks ON ttj_history (project, id) WHERE {}", physical_task_predicate(backend)),
        format!("CREATE INDEX IF NOT EXISTS ttj_records_pending_watch ON ttj_records (kind, deleted, id) WHERE kind = 'run' AND {} IS NOT NULL AND {} IS NULL",
            json_text(backend, "body", "wait,watch,kind"), json_text(backend, "body", "wait,resolved")),
    ] {
        db.execute_unprepared(&statement).await?;
    }
    Ok(())
}
