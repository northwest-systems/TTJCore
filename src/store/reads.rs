use crate::{
    Result,
    context::{self, ContextMode},
    engine::{
        Engine, ICON_KEYS, normalize_path, optional_string, strings, summary_view, text, view,
        watch_kind,
    },
    entity::{active_task_status, history, json_text, record},
    invalid, rule,
};
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, DbBackend, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Select,
    sea_query::{Expr, ExprTrait, Query, SelectStatement, SimpleExpr},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

use history::Column as History;
use record::Column as Record;

const KINDS: &[&str] = &[
    "project",
    "task",
    "ticket",
    "job",
    "run",
    "knowledge",
    "worker",
    "artifact",
];

pub(super) fn is_read(method: &str) -> bool {
    matches!(
        method,
        "project.board"
            | "project.snapshot"
            | "ticket.brief"
            | "ticket.snapshot"
            | "timeline.list"
            | "document.export"
            | "finding.get"
            | "finding.list"
            | "icons.list"
            | "watch.list"
    ) || method
        .split_once('.')
        .is_some_and(|(kind, action)| KINDS.contains(&kind) && matches!(action, "get" | "list"))
}

fn missing() -> crate::Error {
    crate::Error {
        code: -32004,
        message: "Record not found".into(),
    }
}

fn empty_engine() -> Engine {
    Engine {
        rows: Default::default(),
        reserved_ids: BTreeSet::new(),
        changes: vec![],
        actor: vec![],
        reason: String::new(),
        now: String::new(),
    }
}

pub(super) async fn latest_cursor(tx: &DatabaseTransaction) -> Result<i64> {
    Ok(history::Entity::find()
        .select_only()
        .column(History::Id)
        .order_by_desc(History::Id)
        .into_tuple::<i64>()
        .one(tx)
        .await?
        .unwrap_or(0))
}

fn body(tx: &DatabaseTransaction, path: &str) -> SimpleExpr {
    Expr::cust(json_text(tx.get_database_backend(), "body", path))
}

fn status(tx: &DatabaseTransaction) -> SimpleExpr {
    body(tx, "status")
}

fn active(tx: &DatabaseTransaction) -> Condition {
    Condition::any()
        .add(status(tx).is_null())
        .add(status(tx).is_not_in(["completed", "canceled"]))
}

fn records(kind: &str, include_deleted: bool) -> Select<record::Entity> {
    let query = record::Entity::find().filter(Record::Kind.eq(kind));
    if include_deleted {
        query
    } else {
        query.filter(Record::Deleted.eq(false))
    }
}

fn children(kind: &str, parent: &str) -> Select<record::Entity> {
    records(kind, false).filter(Record::Parent.eq(parent))
}

async fn row(
    tx: &DatabaseTransaction,
    id: &str,
    kind: Option<&str>,
    deleted: bool,
) -> Result<record::Model> {
    let mut query = record::Entity::find_by_id(id);
    if let Some(kind) = kind {
        query = query.filter(Record::Kind.eq(kind));
    }
    if !deleted {
        query = query.filter(Record::Deleted.eq(false));
    }
    query.one(tx).await?.ok_or_else(missing)
}

fn extend(engine: &mut Engine, rows: impl IntoIterator<Item = record::Model>) {
    engine
        .rows
        .extend(rows.into_iter().map(|row| (row.id.clone(), row)));
}

async fn load_ids(
    tx: &DatabaseTransaction,
    engine: &mut Engine,
    ids: impl IntoIterator<Item = String>,
) -> Result<()> {
    let ids: Vec<_> = ids
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|id| !engine.rows.contains_key(id))
        .collect();
    for batch in ids.chunks(400) {
        extend(
            engine,
            record::Entity::find()
                .filter(Record::Id.is_in(batch.iter().cloned()))
                .all(tx)
                .await?,
        );
    }
    Ok(())
}

async fn load_children(
    tx: &DatabaseTransaction,
    engine: &mut Engine,
    kind: &str,
    parents: &[String],
    deleted: bool,
) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    for batch in parents.chunks(400) {
        let rows = records(kind, deleted)
            .filter(Record::Parent.is_in(batch.iter().cloned()))
            .order_by_asc(Record::Id)
            .all(tx)
            .await?;
        ids.extend(rows.iter().map(|row| row.id.clone()));
        extend(engine, rows);
    }
    Ok(ids)
}

async fn load_expansion(
    tx: &DatabaseTransaction,
    engine: &mut Engine,
    kind: &str,
    roots: &[record::Model],
    summary: bool,
) -> Result<()> {
    for deleted in [false, true] {
        let ids: Vec<_> = roots
            .iter()
            .filter(|row| row.deleted == deleted)
            .map(|row| row.id.clone())
            .collect();
        match (kind, summary) {
            ("project", false) => {
                load_children(tx, engine, "task", &ids, deleted).await?;
                for kind in ["knowledge", "artifact", "finding"] {
                    load_children(tx, engine, kind, &ids, deleted).await?;
                }
            }
            ("ticket", _) => {
                let jobs = load_children(tx, engine, "job", &ids, deleted).await?;
                if !summary {
                    load_children(tx, engine, "run", &jobs, deleted).await?;
                }
            }
            ("job", false) => {
                load_children(tx, engine, "run", &ids, deleted).await?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parent_ids(kind: &str, project: &str) -> SelectStatement {
    let mut query = Query::select();
    query
        .column(Record::Id)
        .from(record::Entity)
        .and_where(Record::Kind.eq(kind));
    match kind {
        "task" => {
            query.and_where(Record::Parent.eq(project));
        }
        "ticket" => {
            query.and_where(Expr::col(Record::Parent).in_subquery(parent_ids("task", project)));
        }
        "job" => {
            query.and_where(Expr::col(Record::Parent).in_subquery(parent_ids("ticket", project)));
        }
        _ => unreachable!(),
    }
    query
}

fn project_filter(kind: &str, project: &str) -> SimpleExpr {
    match kind {
        "project" => Record::Id.eq(project),
        "ticket" => Expr::col(Record::Parent).in_subquery(parent_ids("task", project)),
        "job" => Expr::col(Record::Parent).in_subquery(parent_ids("ticket", project)),
        "run" => Expr::col(Record::Parent).in_subquery(parent_ids("job", project)),
        "worker" => Expr::cust(if project.is_empty() { "1 = 1" } else { "1 = 0" }),
        _ => Record::Parent.eq(project),
    }
}

fn limit(p: &Value, key: &str, default: Option<u64>) -> Result<Option<u64>> {
    match p.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_u64()
            .filter(|v| *v > 0)
            .map(|v| Some(v.min(200)))
            .ok_or_else(|| invalid(format!("{key} must be a positive integer"))),
    }
}

fn status_filter(
    tx: &DatabaseTransaction,
    p: &Value,
    mut query: Select<record::Entity>,
) -> Result<Select<record::Entity>> {
    if let Some(filter) = p.get("status") {
        let statuses = if let Some(filter) = filter.as_str() {
            vec![filter.to_owned()]
        } else {
            strings(p, "status", true)?
        };
        query = query.filter(status(tx).is_in(statuses));
    }
    if p["active"] == true {
        query = query.filter(active(tx));
    }
    Ok(query)
}

fn page_query(
    p: &Value,
    query: Select<record::Entity>,
    limit: Option<u64>,
) -> Result<Select<record::Entity>> {
    let mut query = query.order_by_asc(Record::Id);
    if let Some(cursor) = optional_string(p, "cursor")? {
        query = query.filter(Record::Id.gt(cursor));
    }
    Ok(query.limit(limit.map(|n| n + 1)))
}

fn take_page(rows: &mut Vec<record::Model>, limit: Option<u64>) -> Option<String> {
    if let Some(limit) = limit
        && rows.len() > limit as usize
    {
        rows.truncate(limit as usize);
        return rows.last().map(|row| row.id.clone());
    }
    None
}

fn path_filter(tx: &DatabaseTransaction, path: &str, overlap: bool) -> SimpleExpr {
    let backend = tx.get_database_backend();
    let source = if backend == DbBackend::Postgres {
        "json_array_elements_text(COALESCE(body -> 'paths', '[]')) AS paths(value)"
    } else {
        "json_each(body, '$.paths') AS paths"
    };
    let criteria = if overlap {
        "paths.value = ? OR substr(paths.value, 1, length(?) + 1) = (? || '/') OR substr(?, 1, length(paths.value) + 1) = (paths.value || '/')"
    } else {
        "paths.value = ?"
    };
    let pattern = if backend == DbBackend::Postgres {
        let mut index = 0;
        criteria
            .chars()
            .map(|c| {
                if c == '?' {
                    index += 1;
                    format!("${index}")
                } else {
                    c.to_string()
                }
            })
            .collect::<String>()
    } else {
        criteria.to_owned()
    };
    Expr::cust_with_values(
        format!("EXISTS (SELECT 1 FROM {source} WHERE {pattern})"),
        std::iter::repeat_n(path.to_owned(), if overlap { 4 } else { 1 }),
    )
}

async fn list(tx: &DatabaseTransaction, kind: &str, p: &Value) -> Result<Value> {
    let mut engine = empty_engine();
    let mut query = records(kind, p["include_deleted"] == true);
    if kind == "artifact" {
        row(tx, &text(p, "parent")?, Some("project"), false).await?;
    }
    if kind == "knowledge" && (p.get("task").is_some() || p.get("ticket").is_some()) {
        if ["parent", "project", "include_deleted"]
            .iter()
            .any(|key| p.get(key).is_some())
        {
            return Err(invalid("Use a work scope or Project listing options"));
        }
        let (work, project) = match (optional_string(p, "task")?, optional_string(p, "ticket")?) {
            (Some(task), None) => {
                let task = row(tx, &task, Some("task"), false).await?;
                let project = task.parent.clone();
                (task, project)
            }
            (None, Some(ticket)) => {
                let ticket = row(tx, &ticket, Some("ticket"), false).await?;
                let task = row(tx, &text(&ticket.body, "task")?, Some("task"), false).await?;
                (ticket, task.parent)
            }
            _ => return Err(invalid("Specify only one of task or ticket")),
        };
        query = query
            .filter(Record::Parent.eq(project))
            .filter(status(tx).eq("active"))
            .filter(Record::Id.is_in(strings(&work.body, "knowledges", false)?));
    } else {
        if let Some(parent) = optional_string(p, "parent")? {
            query = query.filter(Record::Parent.eq(parent));
        }
        if let Some(project) = if kind == "finding" {
            Some(text(p, "project")?)
        } else {
            optional_string(p, "project")?
        } {
            if kind == "finding" {
                row(tx, &project, Some("project"), false).await?;
            }
            query = query.filter(project_filter(kind, &project));
        }
    }
    if kind == "finding" {
        if let Some(kind) = optional_string(p, "kind")? {
            if !matches!(kind.as_str(), "issue" | "proposal") {
                return Err(invalid("Invalid Finding kind"));
            }
            query = query.filter(body(tx, "kind").eq(kind));
        }
        if let Some(path) = optional_string(p, "path")? {
            query = query.filter(path_filter(tx, &normalize_path(&path), false));
        }
    }
    let limit = limit(
        p,
        "limit",
        (kind == "finding" || p.get("cursor").is_some()).then_some(50),
    )?;
    let mut roots = page_query(p, status_filter(tx, p, query)?, limit)?
        .all(tx)
        .await?;
    let next = take_page(&mut roots, limit);
    let summary = p["summary"] == true;
    load_expansion(tx, &mut engine, kind, &roots, summary).await?;
    let items: Vec<_> = roots
        .iter()
        .map(|row| {
            if summary {
                summary_view(row)
            } else {
                engine.record_view(row)
            }
        })
        .collect();
    Ok(
        json!({"items":items,"cursor":latest_cursor(tx).await?,"next_cursor":next,"has_more":next.is_some()}),
    )
}

async fn timeline_rows(
    tx: &DatabaseTransaction,
    project: &str,
    before: Option<i64>,
    limit: Option<u64>,
) -> Result<Vec<history::Model>> {
    let mut query = history::Entity::find()
        .filter(History::Project.eq(project))
        .order_by_desc(History::Id)
        .limit(limit);
    if let Some(before) = before {
        query = query.filter(History::Id.lt(before));
    }
    Ok(query.all(tx).await?)
}

async fn timeline_page(tx: &DatabaseTransaction, p: &Value) -> Result<Value> {
    let project = text(p, "project")?;
    row(tx, &project, Some("project"), p["include_deleted"] == true).await?;
    let limit = limit(p, "limit", Some(50))?.unwrap() as usize;
    let before = match p.get("before_cursor") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_i64()
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("before_cursor must be a positive integer"))?,
        ),
    };
    let mut events = timeline_rows(tx, &project, before, Some(limit as u64 + 1)).await?;
    let more = events.len() > limit;
    events.truncate(limit);
    let next = more.then(|| events.last().unwrap().id);
    let mut engine = empty_engine();
    load_event_targets(tx, &mut engine, &events).await?;
    if p.get("limit").is_some() || p.get("before_cursor").is_some() || p["paginated"] == true {
        let items = super::timeline(&project, &events, &engine.rows);
        return Ok(
            json!({"items":items,"next_cursor":next,"has_more":more,"cursor":latest_cursor(tx).await?}),
        );
    }
    events.reverse();
    Ok(super::timeline(&project, &events, &engine.rows))
}

async fn load_event_targets(
    tx: &DatabaseTransaction,
    engine: &mut Engine,
    events: &[history::Model],
) -> Result<()> {
    let ids: BTreeSet<_> = events
        .iter()
        .filter(|event| {
            [&event.after, &event.before].iter().all(|side| {
                side.as_ref()
                    .is_none_or(|value| Value::is_null(&value["kind"]))
            })
        })
        .map(|event| event.target.clone())
        .collect();
    load_ids(tx, engine, ids).await
}

async fn watches(tx: &DatabaseTransaction, p: &Value, max: Option<u64>) -> Result<Vec<Value>> {
    Engine::allowed(p, &["project", "ticket", "kind", "active", "limit"])?;
    let project = optional_string(p, "project")?;
    let ticket = optional_string(p, "ticket")?;
    let kind = optional_string(p, "kind")?;
    let mut declared = records("watch", false);
    let mut waits = records("run", false)
        .filter(Expr::cust("kind = 'run'"))
        .filter(body(tx, "wait,watch,kind").is_not_null())
        .filter(body(tx, "wait,resolved").is_null());
    let mut eligible_jobs = Query::select();
    eligible_jobs
        .column(Record::Id)
        .from(record::Entity)
        .and_where(Record::Kind.eq("job"))
        .and_where(Record::Deleted.eq(false))
        .and_where(status(tx).is_not_in(["completed", "canceled"]));
    if let Some(project) = &project {
        declared = declared.filter(Record::Parent.eq(project));
        eligible_jobs.and_where(project_filter("job", project));
    }
    if let Some(ticket) = &ticket {
        declared = declared.filter(body(tx, "ticket").eq(ticket));
        eligible_jobs.and_where(Record::Parent.eq(ticket));
    }
    if let Some(kind) = &kind {
        watch_kind(kind)?;
        declared = declared.filter(body(tx, "kind").eq(kind));
        waits = waits.filter(body(tx, "wait,watch,kind").eq(kind));
    }
    if p["active"] == true {
        declared = declared.filter(status(tx).eq("active"));
    }
    waits = waits.filter(Expr::col(Record::Parent).in_subquery(eligible_jobs));
    let declared = declared.order_by_asc(Record::Id).limit(max).all(tx).await?;
    let runs = waits.order_by_asc(Record::Id).limit(max).all(tx).await?;
    let mut engine = empty_engine();
    let mut parents: Vec<_> = runs.iter().filter_map(|row| row.parent.clone()).collect();
    for _ in 0..3 {
        load_ids(tx, &mut engine, parents.clone()).await?;
        parents = parents
            .iter()
            .filter_map(|id| engine.rows.get(id)?.parent.clone())
            .collect();
    }

    let mut items: Vec<_> = declared
        .into_iter()
        .map(|row| {
            let mut body = row.body;
            body["source"] = json!("declared");
            body
        })
        .collect();
    for run in runs {
        let job = engine
            .rows
            .get(run.parent.as_deref().unwrap())
            .ok_or_else(missing)?;
        let task = engine
            .rows
            .get(job.parent.as_deref().unwrap())
            .and_then(|ticket| engine.rows.get(ticket.parent.as_deref()?))
            .ok_or_else(missing)?;
        let mut watch = run.body["wait"]["watch"].clone();
        for (key, value) in [
            ("id", json!(format!("watch-{}", run.id))),
            ("run", json!(run.id)),
            ("job", json!(job.id)),
            ("ticket", json!(job.parent)),
            ("project", json!(task.parent)),
            ("status", json!("active")),
            ("source", json!("run_wait")),
        ] {
            watch[key] = value;
        }
        items.push(watch);
    }
    items.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    if let Some(max) = max {
        items.truncate(max as usize);
    }
    Ok(items)
}

async fn icons(
    tx: &DatabaseTransaction,
    project: Option<&str>,
    inherit: bool,
) -> Result<Vec<Value>> {
    let mut scopes = Condition::any();
    if inherit || project.is_none() {
        scopes = scopes.add(Record::Parent.is_null());
    }
    if let Some(project) = project {
        scopes = scopes.add(Record::Parent.eq(project));
    }
    let mut by_key = std::collections::BTreeMap::new();
    for row in records("icon", false)
        .filter(scopes)
        .order_by_asc(Record::Id)
        .all(tx)
        .await?
    {
        let mut icon = row.body;
        icon.as_object_mut().unwrap().remove("id");
        let key = text(&icon, "key")?;
        if icon["project"].is_string() || !by_key.contains_key(&key) {
            by_key.insert(key, icon);
        }
    }
    Ok(by_key.into_values().collect())
}

fn compact_jobs(tx: &DatabaseTransaction, ticket: &str) -> Select<record::Entity> {
    let json = if tx.get_database_backend() == DbBackend::Postgres {
        "json_build_object('id', id, 'title', body->'title', 'status', body->'status', 'block', body->'block')"
    } else {
        "json_object('id', id, 'title', json_extract(body, '$.title'), 'status', json_extract(body, '$.status'), 'block', json_extract(body, '$.block'))"
    };
    children("job", ticket)
        .select_only()
        .columns([
            Record::Id,
            Record::Kind,
            Record::Parent,
            Record::Revision,
            Record::Started,
            Record::Deleted,
            Record::Active,
            Record::Flags,
        ])
        .column_as(Expr::cust(json), "body")
}

async fn ticket_snapshot(tx: &DatabaseTransaction, method: &str, p: &Value) -> Result<Value> {
    let mut engine = empty_engine();
    let fields: &[_] = if method == "ticket.brief" {
        &["id", "paths", "status"]
    } else {
        &["id", "compact", "paths", "status"]
    };
    Engine::allowed(p, fields)?;
    let target = row(tx, &text(p, "id")?, None, false).await?;
    let ticket = match target.kind.as_str() {
        "ticket" => target.clone(),
        "job" => row(tx, target.parent.as_deref().unwrap(), Some("ticket"), false).await?,
        _ => return Err(invalid("id must identify a Ticket or Job")),
    };
    let task = row(tx, ticket.parent.as_deref().unwrap(), Some("task"), false).await?;
    let project = task.parent.as_deref().unwrap();
    let compact = method == "ticket.brief" || p["compact"] == true;
    extend(&mut engine, [target.clone(), ticket.clone(), task.clone()]);
    let job_ids = if compact {
        let peers = compact_jobs(tx, &ticket.id).all(tx).await?;
        extend(&mut engine, peers);
        extend(&mut engine, [target.clone()]);
        let selected = if target.kind == "job" {
            Some(target.clone())
        } else {
            engine.current(&ticket)?
        };
        if let Some(job) = selected {
            if job.id != target.id {
                extend(&mut engine, [row(tx, &job.id, Some("job"), false).await?]);
            }
            let order = Expr::cust(format!(
                "COALESCE(CAST({} AS BIGINT), 0)",
                json_text(tx.get_database_backend(), "flags", "order")
            ));
            let latest = children("run", &job.id)
                .order_by_desc(order)
                .order_by_desc(Record::Id)
                .one(tx)
                .await?;
            extend(&mut engine, latest);
        }
        Vec::new()
    } else {
        load_children(
            tx,
            &mut engine,
            "job",
            std::slice::from_ref(&ticket.id),
            false,
        )
        .await?
    };
    if !compact {
        load_children(tx, &mut engine, "run", &job_ids, false).await?;
    }
    let mut ids = strings(&ticket.body, "knowledges", false)?;
    ids.push(project.to_owned());
    load_ids(tx, &mut engine, ids).await?;
    let mut request = p.clone();
    request["compact"] = json!(compact);
    let mut result = engine.ticket_snapshot(&request)?;
    result["cursor"] = json!(latest_cursor(tx).await?);
    if compact {
        let selected = result["job"]["record"]["id"]
            .as_str()
            .and_then(|id| engine.rows.get(id));
        let mut paths: BTreeSet<_> = strings(p, "paths", false)?.into_iter().collect();
        paths.extend(strings(&ticket.body, "paths", false)?);
        if let Some(job) = selected {
            paths.extend(strings(&job.body, "paths", false)?);
        }
        let empty_scope = Expr::cust(if tx.get_database_backend() == DbBackend::Postgres {
            "COALESCE(json_array_length(body->'paths'), 0) = 0"
        } else {
            "COALESCE(json_array_length(body, '$.paths'), 0) = 0"
        });
        let ticket_match = if tx.get_database_backend() == DbBackend::Postgres {
            "EXISTS (SELECT 1 FROM json_array_elements_text(COALESCE(body->'tickets', '[]')) AS tickets(value) WHERE tickets.value = $1)"
        } else {
            "EXISTS (SELECT 1 FROM json_each(body, '$.tickets') AS tickets WHERE tickets.value = ?)"
        };
        let mut scope = Condition::any()
            .add(empty_scope)
            .add(Expr::cust_with_values(ticket_match, [&ticket.id]));
        for path in paths
            .iter()
            .map(|path| normalize_path(path))
            .filter(|path| !path.is_empty())
        {
            scope = scope.add(path_filter(tx, &path, true));
        }
        let finding_query = children("finding", project);
        let finding_query = if p.get("status").is_some() {
            status_filter(tx, p, finding_query)?
        } else {
            finding_query.filter(status(tx).is_in(["open", "triaged", "accepted", "deferred"]))
        };
        let known = finding_query
            .filter(scope)
            .order_by_desc(Record::Id)
            .limit(20)
            .all(tx)
            .await?
            .into_iter()
            .map(|row| {
                json!({
                    "id":row.id,"kind":row.body["kind"],"status":row.body["status"],
                    "summary":crate::engine::one_line(&row.body["summary"], 120)
                })
            })
            .collect::<Vec<_>>();
        result["findings"] = json!(known);
        let icons: Vec<_> = icons(tx, Some(project), false)
            .await?
            .into_iter()
            .map(|icon| icon["key"].clone())
            .collect();
        if !icons.is_empty() {
            result["icons"] = json!(icons);
        }
    }
    Ok(result)
}

async fn project_view(tx: &DatabaseTransaction, p: &Value, board: bool) -> Result<Value> {
    let project = row(tx, &text(p, "id")?, Some("project"), false).await?;
    let mut engine = empty_engine();
    let mut task_query = children("task", &project.id);
    if board {
        task_query =
            task_query.filter(Expr::cust(active_task_status(tx.get_database_backend())).eq(true));
    }
    let tasks = task_query.order_by_asc(Record::Id).all(tx).await?;
    let task_ids: Vec<_> = tasks.iter().map(|row| row.id.clone()).collect();
    let ticket_ids = load_children(tx, &mut engine, "ticket", &task_ids, false).await?;
    let job_ids = load_children(tx, &mut engine, "job", &ticket_ids, false).await?;
    if !board {
        load_children(tx, &mut engine, "run", &job_ids, true).await?;
    }
    let knowledge = children("knowledge", &project.id)
        .filter(status(tx).eq("active"))
        .order_by_asc(Record::Id)
        .all(tx)
        .await?;
    let tree: Vec<_> = tasks
        .iter()
        .map(|task| {
            let tickets: Vec<_> = engine
                .children(&task.id)
                .iter()
                .map(|ticket| {
                    let mut jobs = engine.children(&ticket.id);
                    jobs.retain(|job| job.kind == "job" && (!board || !job.deleted));
                    jobs.sort_by_key(|job| job.flags["order"].as_u64().unwrap_or(0));
                    let item = if board {
                        summary_view(ticket)
                    } else {
                        engine.record_view(ticket)
                    };
                    let jobs: Vec<_> = jobs
                        .iter()
                        .map(|job| {
                            if board {
                                summary_view(job)
                            } else {
                                engine.record_view(job)
                            }
                        })
                        .collect();
                    json!({"ticket":item,"jobs":jobs})
                })
                .collect();
            let item = if board {
                summary_view(task)
            } else {
                engine.record_view(task)
            };
            json!({"task":item,"tickets":tickets})
        })
        .collect();
    let cursor = latest_cursor(tx).await?;
    if board {
        let completed = children("task", &project.id)
            .filter(status(tx).eq("completed"))
            .count(tx)
            .await?;
        let canceled = children("task", &project.id)
            .filter(status(tx).eq("canceled"))
            .count(tx)
            .await?;
        let watches = watches(tx, &json!({"project":project.id,"active":true}), None).await?;
        let knowledge: Vec<_> = knowledge
            .iter()
            .map(|row| summary_view(row)["record"].clone())
            .collect();
        return Ok(
            json!({"project":view(&project),"tasks":tree,"cursor":cursor,"knowledge":knowledge,
            "watches":watches,"completed":completed,"canceled":canceled}),
        );
    }

    let include_timeline = p["include_timeline"] != false;
    let limit = limit(p, "timeline_limit", None)?;
    let mut events = if include_timeline {
        timeline_rows(tx, &project.id, None, limit).await?
    } else {
        vec![]
    };
    events.reverse();
    let mut dependencies = BTreeSet::new();
    for ticket in ticket_ids.iter().filter_map(|id| engine.rows.get(id)) {
        dependencies.extend(strings(&ticket.body, "depends", false)?);
    }
    for event in &events {
        for side in [&event.before, &event.after].into_iter().flatten() {
            dependencies.extend(strings(&side["record"], "depends", false)?);
        }
    }
    load_ids(tx, &mut engine, dependencies.iter().cloned()).await?;
    let mut referenced_jobs = Vec::new();
    for id in &dependencies {
        if let Some(ticket) = engine.rows.get(id)
            && ticket.kind == "ticket"
        {
            referenced_jobs.push(ticket.id.clone());
        }
    }
    let expanded = load_children(tx, &mut engine, "job", &referenced_jobs, true).await?;
    load_children(tx, &mut engine, "run", &expanded, true).await?;
    let mut dependency_views = Vec::new();
    for id in dependencies {
        if let Some(ticket) = engine.rows.get(&id) {
            if ticket.kind == "ticket" {
                dependency_views.push(engine.record_view(ticket));
            }
        } else if let Some(event) = history::Entity::find()
            .filter(History::Target.eq(&id))
            .order_by_desc(History::Id)
            .one(tx)
            .await?
            && let Some(mut summary) = event.after.or(event.before)
        {
            summary["deleted"] = json!(true);
            summary["physical"] = json!(true);
            summary["active"] = json!(false);
            dependency_views.push(summary);
        }
    }
    let knowledge: Vec<_> = knowledge
        .iter()
        .map(|row| engine.record_view(row))
        .collect();
    let mut result = json!({"project":view(&project),"tasks":tree,"cursor":cursor,
        "knowledge":knowledge,"dependencies":dependency_views});
    if include_timeline {
        load_event_targets(tx, &mut engine, &events).await?;
        result["timeline"] = super::timeline(&project.id, &events, &engine.rows);
    }
    Ok(result)
}

async fn export(tx: &DatabaseTransaction, p: &Value) -> Result<Value> {
    let mut engine = empty_engine();
    let project = optional_string(p, "project")?;
    let tickets = strings(p, "tickets", false)?;
    let mut query = records("ticket", false);
    if let Some(project) = &project {
        extend(
            &mut engine,
            [row(tx, project, Some("project"), false).await?],
        );
        for kind in ["task", "knowledge", "artifact", "finding"] {
            load_children(tx, &mut engine, kind, std::slice::from_ref(project), false).await?;
        }
        query = query.filter(project_filter("ticket", project));
    }
    if !tickets.is_empty() {
        query = query.filter(Record::Id.is_in(tickets.clone()));
        load_ids(tx, &mut engine, tickets.clone()).await?;
    }
    let roots = query.order_by_asc(Record::Id).all(tx).await?;
    load_expansion(tx, &mut engine, "ticket", &roots, false).await?;
    let mut ids: Vec<_> = roots.iter().filter_map(|row| row.parent.clone()).collect();
    load_ids(tx, &mut engine, ids.clone()).await?;
    ids = ids
        .iter()
        .filter_map(|id| engine.rows.get(id)?.parent.clone())
        .collect();
    if tickets.is_empty() {
        extend(&mut engine, records("worker", false).all(tx).await?);
    } else {
        for root in &roots {
            ids.push(text(&root.body, "worker")?);
        }
    }
    load_ids(tx, &mut engine, ids).await?;
    extend(&mut engine, roots);
    Ok(engine.export(p)?.to_value())
}

pub(super) async fn execute(tx: &DatabaseTransaction, method: &str, p: &Value) -> Result<Value> {
    match method {
        "document.export" => export(tx, p).await,
        "timeline.list" => timeline_page(tx, p).await,
        "ticket.snapshot" | "ticket.brief" => ticket_snapshot(tx, method, p).await,
        "project.snapshot" | "project.board" => {
            project_view(tx, p, method == "project.board").await
        }
        "watch.list" => Ok(json!({"items":watches(tx, p, limit(p, "limit", None)?).await?})),
        "icons.list" => {
            let project = optional_string(p, "project")?;
            if let Some(project) = &project {
                row(tx, project, Some("project"), false).await?;
            }
            Ok(json!({"standard":ICON_KEYS,"custom":icons(tx, project.as_deref(), true).await?}))
        }
        _ => {
            let (kind, action) = method.split_once('.').unwrap();
            if action == "list" {
                return list(tx, kind, p).await;
            }
            let target = row(
                tx,
                &text(p, "id")?,
                Some(kind),
                p["include_deleted"] == true,
            )
            .await?;
            let mut engine = empty_engine();
            let summary = p["summary"] == true;
            load_expansion(
                tx,
                &mut engine,
                kind,
                std::slice::from_ref(&target),
                summary,
            )
            .await?;
            Ok(if summary {
                summary_view(&target)
            } else {
                engine.record_view(&target)
            })
        }
    }
}

pub(super) async fn load_registry_mutation(
    tx: &DatabaseTransaction,
    method: &str,
    p: &Value,
) -> Result<Engine> {
    let mut engine = empty_engine();
    let project = optional_string(p, "project")?;
    let id = if matches!(method, "icons.upsert" | "icons.delete") {
        Some(crate::engine::icon_id(project.as_deref(), &text(p, "key")?))
    } else {
        optional_string(p, "id")?
    };
    load_ids(tx, &mut engine, id.iter().chain(project.iter()).cloned()).await?;

    if method == "finding.report" {
        let project = text(p, "project")?;
        let (_, fingerprint) =
            crate::engine::finding_key(p, &text(p, "kind")?, &text(p, "summary")?)?;
        extend(
            &mut engine,
            children("finding", &project)
                .filter(body(tx, "fingerprint").eq(fingerprint))
                .order_by_desc(Record::Id)
                .one(tx)
                .await?,
        );
    }
    let mut work: Vec<_> = ["ticket", "job"]
        .iter()
        .filter_map(|key| p[*key].as_str().map(str::to_owned))
        .collect();
    work.extend(strings(p, "tickets", false)?);
    if method == "watch.upsert"
        && let Some(id) = &id
    {
        if let Some(row) = engine.rows.get(id) {
            work.extend(
                ["ticket", "job"]
                    .iter()
                    .filter_map(|key| row.body[*key].as_str().map(str::to_owned)),
            );
        } else if history::Entity::find()
            .filter(History::Target.eq(id))
            .select_only()
            .column(History::Id)
            .into_tuple::<i64>()
            .one(tx)
            .await?
            .is_some()
        {
            engine.reserved_ids.insert(id.clone());
        }
    }
    work.extend(id);
    for _ in 0..4 {
        if work.is_empty() {
            break;
        }
        load_ids(tx, &mut engine, work.iter().cloned()).await?;
        work = work
            .iter()
            .filter_map(|id| engine.rows.get(id)?.parent.clone())
            .collect();
    }

    Ok(engine)
}

fn is_terminal_status(body: &Value) -> bool {
    matches!(body["status"].as_str(), Some("completed" | "canceled"))
}

fn has_pending_wait(engine: &Engine, job_id: &str) -> bool {
    engine.children(job_id).iter().any(|run| {
        run.kind == "run"
            && !run.deleted
            && run.body["wait"].is_object()
            && Value::is_null(&run.body["wait"]["resolved"])
    })
}

fn dependencies_satisfied(engine: &Engine, ticket: &record::Model) -> Result<bool> {
    for dep_id in strings(&ticket.body, "depends", false)? {
        let Some(dep) = engine.rows.get(&dep_id) else {
            return Ok(false);
        };
        if dep.kind != "ticket" || dep.deleted || dep.body["status"] != "completed" {
            return Ok(false);
        }
    }
    Ok(true)
}

fn job_is_startable_todo(
    engine: &Engine,
    task: &record::Model,
    ticket: &record::Model,
    job: &record::Model,
) -> Result<bool> {
    if task.deleted || task.body["status"] == "paused" || is_terminal_status(&task.body) {
        return Ok(false);
    }
    if ticket.deleted
        || matches!(
            ticket.body["status"].as_str(),
            Some("paused" | "completed" | "canceled" | "blocked" | "waiting")
        )
        || ticket.flags["blocked"] == true
        || ticket.flags["waiting"] == true
    {
        return Ok(false);
    }
    if !dependencies_satisfied(engine, ticket)? {
        return Ok(false);
    }
    if job.deleted
        || job.body["status"] != "todo"
        || job.flags["blocked"] == true
        || job.flags["waiting"] == true
        || has_pending_wait(engine, &job.id)
    {
        return Ok(false);
    }
    Ok(engine
        .current(ticket)?
        .is_some_and(|current| current.id == job.id))
}

fn optional_actor(p: &Value) -> Result<Option<String>> {
    match p.get("actor") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value.clone())),
        Some(Value::Array(items)) if items.len() == 1 => match items[0].as_str() {
            Some(value) if !value.trim().is_empty() => Ok(Some(value.to_owned())),
            _ => Err(invalid("actor must be a non-empty worker ID")),
        },
        _ => Err(invalid("actor must be a non-empty worker ID")),
    }
}

pub(super) async fn context_resume(
    tx: &DatabaseTransaction,
    p: &Value,
    home: Option<&Path>,
) -> Result<Value> {
    Engine::allowed(p, &["id"])?;
    let target = row(tx, &text(p, "id")?, None, false).await?;
    let mut engine = empty_engine();
    let (ticket, job) = match target.kind.as_str() {
        "ticket" => {
            load_children(
                tx,
                &mut engine,
                "job",
                std::slice::from_ref(&target.id),
                false,
            )
            .await?;
            extend(&mut engine, [target.clone()]);
            let current = engine
                .current(&target)?
                .ok_or_else(|| rule("Ticket has no remaining runnable Job"))?;
            (target, current)
        }
        "job" => {
            if is_terminal_status(&target.body) {
                return Err(rule("Job is already terminal"));
            }
            let ticket = row(tx, target.parent.as_deref().unwrap(), Some("ticket"), false).await?;
            (ticket, target)
        }
        _ => return Err(invalid("id must identify a Ticket or Job")),
    };
    let brief = ticket_snapshot(tx, "ticket.brief", &json!({"id": job.id})).await?;
    let worker = ticket.body["worker"].as_str().unwrap_or_default();
    let task_id = ticket.parent.as_deref().unwrap_or_default();
    let selector = context::profile_selector(home);
    let resume_prompt =
        context::build_resume_prompt(worker, &ticket.id, &job.id, selector.as_deref());
    Ok(json!({
        "worker": worker,
        "task_id": task_id,
        "ticket_id": ticket.id,
        "ticket_title": ticket.body["title"],
        "job_id": job.id,
        "job_title": job.body["title"],
        "resume_prompt": resume_prompt,
        "brief_size": context::brief_size(&brief),
    }))
}

pub(super) async fn context_transition(
    tx: &DatabaseTransaction,
    p: &Value,
    home: Option<&Path>,
) -> Result<Value> {
    Engine::allowed(p, &["id", "actor"])?;
    let id = text(p, "id")?;
    let actor = optional_actor(p)?;
    let mode = match home {
        Some(path) => context::read_mode(path).map_err(|error| rule(error.to_string()))?,
        None => ContextMode::Off,
    };
    if mode == ContextMode::Off {
        return Ok(json!({"mode": "off", "should_propose": false}));
    }
    let target = row(tx, &id, None, false).await?;
    if !matches!(target.kind.as_str(), "job" | "ticket") || target.body["status"] != "completed" {
        return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
    }

    let completed_ticket = if target.kind == "job" {
        let ticket = row(tx, target.parent.as_deref().unwrap(), Some("ticket"), false).await?;
        let task = row(tx, ticket.parent.as_deref().unwrap(), Some("task"), false).await?;
        let mut engine = empty_engine();
        extend(&mut engine, [task.clone(), ticket.clone()]);
        let job_ids = load_children(
            tx,
            &mut engine,
            "job",
            std::slice::from_ref(&ticket.id),
            false,
        )
        .await?;
        load_children(tx, &mut engine, "run", &job_ids, false).await?;
        load_ids(tx, &mut engine, strings(&ticket.body, "depends", false)?).await?;

        if let Some(next_job) = engine.current(&ticket)? {
            if mode != ContextMode::Job {
                return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
            }
            if let Some(actor_id) = actor.as_deref()
                && ticket.body["worker"].as_str() != Some(actor_id)
            {
                return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
            }
            if !job_is_startable_todo(&engine, &task, &ticket, &next_job)? {
                return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
            }
            let brief = ticket_snapshot(tx, "ticket.brief", &json!({"id": next_job.id})).await?;
            let worker = ticket.body["worker"].as_str().unwrap_or_default();
            let selector = context::profile_selector(home);
            let resume_prompt = context::build_resume_prompt(
                worker,
                &ticket.id,
                &next_job.id,
                selector.as_deref(),
            );
            return Ok(json!({
                "mode": mode.as_str(),
                "should_propose": true,
                "boundary": "job",
                "dedupe_key": format!("job:{}:rev:{}", target.id, target.revision),
                "completed": {
                    "kind": "job",
                    "id": target.id,
                    "title": target.body["title"],
                    "ticket_id": ticket.id,
                    "ticket_title": ticket.body["title"],
                },
                "selection": "unique",
                "next": {
                    "kind": "job",
                    "worker": worker,
                    "task_id": task.id,
                    "ticket_id": ticket.id,
                    "ticket_title": ticket.body["title"],
                    "job_id": next_job.id,
                    "job_title": next_job.body["title"],
                    "resume_prompt": resume_prompt,
                    "brief_size": context::brief_size(&brief),
                },
                "candidates": [],
            }));
        }
        if ticket.body["status"] != "completed" {
            return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
        }
        ticket
    } else {
        target
    };

    let completed_task = row(
        tx,
        completed_ticket.parent.as_deref().unwrap(),
        Some("task"),
        false,
    )
    .await?;
    let project_id = completed_task.parent.as_deref().unwrap();

    let mut engine = empty_engine();
    let tasks = children("task", project_id)
        .order_by_asc(Record::Id)
        .all(tx)
        .await?;
    let task_ids: Vec<_> = tasks.iter().map(|t| t.id.clone()).collect();
    extend(&mut engine, tasks);
    let ticket_ids = load_children(tx, &mut engine, "ticket", &task_ids, false).await?;
    let job_ids = load_children(tx, &mut engine, "job", &ticket_ids, false).await?;
    load_children(tx, &mut engine, "run", &job_ids, false).await?;

    let mut dep_ids = Vec::new();
    for ticket_id in &ticket_ids {
        if let Some(ticket) = engine.rows.get(ticket_id) {
            dep_ids.extend(strings(&ticket.body, "depends", false)?);
        }
    }
    load_ids(tx, &mut engine, dep_ids).await?;

    let mut tier1 = Vec::new();
    let mut tier2 = Vec::new();
    let mut tier3 = Vec::new();

    for ticket_id in &ticket_ids {
        if ticket_id == &completed_ticket.id {
            continue;
        }
        let Some(cand) = engine.rows.get(ticket_id).cloned() else {
            continue;
        };
        if cand.deleted || cand.body["status"] != "todo" {
            continue;
        }
        if let Some(actor_id) = actor.as_deref()
            && cand.body["worker"].as_str() != Some(actor_id)
        {
            continue;
        }
        let Some(parent_task_id) = cand.parent.as_deref() else {
            continue;
        };
        let Some(parent_task) = engine.rows.get(parent_task_id).cloned() else {
            continue;
        };
        let Some(first_job) = engine.current(&cand)? else {
            continue;
        };
        if !job_is_startable_todo(&engine, &parent_task, &cand, &first_job)? {
            continue;
        }
        let depends = strings(&cand.body, "depends", false)?;
        let item = (cand, first_job);
        if depends.iter().any(|dep| dep == &completed_ticket.id) {
            tier1.push(item);
        } else if item.0.parent == completed_ticket.parent {
            tier2.push(item);
        } else {
            tier3.push(item);
        }
    }

    let mut chosen = if !tier1.is_empty() {
        tier1
    } else if !tier2.is_empty() {
        tier2
    } else {
        tier3
    };
    chosen.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));

    if chosen.is_empty() {
        return Ok(json!({"mode": mode.as_str(), "should_propose": false}));
    }

    let dedupe_key = format!(
        "ticket:{}:rev:{}",
        completed_ticket.id, completed_ticket.revision
    );
    let completed = json!({
        "kind": "ticket",
        "id": completed_ticket.id,
        "title": completed_ticket.body["title"],
        "ticket_id": completed_ticket.id,
        "ticket_title": completed_ticket.body["title"],
    });

    if chosen.len() == 1 {
        let (next_ticket, next_job) = &chosen[0];
        let brief = ticket_snapshot(tx, "ticket.brief", &json!({"id": next_job.id})).await?;
        let worker = next_ticket.body["worker"].as_str().unwrap_or_default();
        let selector = context::profile_selector(home);
        let resume_prompt = context::build_resume_prompt(
            worker,
            &next_ticket.id,
            &next_job.id,
            selector.as_deref(),
        );
        return Ok(json!({
            "mode": mode.as_str(),
            "should_propose": true,
            "boundary": "ticket",
            "dedupe_key": dedupe_key,
            "completed": completed,
            "selection": "unique",
            "next": {
                "kind": "ticket",
                "worker": worker,
                "task_id": next_ticket.parent,
                "ticket_id": next_ticket.id,
                "ticket_title": next_ticket.body["title"],
                "job_id": next_job.id,
                "job_title": next_job.body["title"],
                "resume_prompt": resume_prompt,
                "brief_size": context::brief_size(&brief),
            },
            "candidates": [],
        }));
    }

    let candidates: Vec<_> = chosen
        .iter()
        .map(|(next_ticket, next_job)| {
            json!({
                "worker": next_ticket.body["worker"],
                "task_id": next_ticket.parent,
                "ticket_id": next_ticket.id,
                "ticket_title": next_ticket.body["title"],
                "job_id": next_job.id,
                "job_title": next_job.body["title"],
            })
        })
        .collect();

    Ok(json!({
        "mode": mode.as_str(),
        "should_propose": true,
        "boundary": "ticket",
        "dedupe_key": dedupe_key,
        "completed": completed,
        "selection": "ambiguous",
        "next": Value::Null,
        "candidates": candidates,
    }))
}
