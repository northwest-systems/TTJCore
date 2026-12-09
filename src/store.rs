use crate::{
    PROTOCOL_VERSION, Result, conflict,
    context::{self, ContextMode},
    engine::{Engine, history_summary, history_view, strings, text, view},
    entity::{history, meta, operation, record},
    invalid, rule, supported_protocol,
};
use sea_orm::{
    ActiveModelTrait,
    ActiveValue::Set,
    ColumnTrait, ConnectOptions, ConnectionTrait, Database, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, Schema, Statement, TransactionTrait,
    sea_query::{Expr, OnConflict},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

mod reads;

pub struct Store {
    pub db: DatabaseConnection,
    changes: tokio::sync::broadcast::Sender<i64>,
    home: Option<PathBuf>,
}
impl Store {
    pub async fn connect(url: &str, initialize: bool) -> Result<Self> {
        Self::open(url, initialize, false).await
    }

    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.home = Some(home);
        self
    }

    pub(crate) async fn open(url: &str, initialize: bool, migrating: bool) -> Result<Self> {
        if !url.starts_with("sqlite:")
            && !url.starts_with("postgres://")
            && !url.starts_with("postgresql://")
        {
            return Err(invalid("Use a SQLite or PostgreSQL database URL"));
        }
        let mut options = ConnectOptions::new(url);
        options.max_connections(1).sqlx_logging(false);
        let db = Database::connect(options).await?;
        if initialize {
            let schema = Schema::new(db.get_database_backend());
            let backend = db.get_database_backend();
            for mut statement in [
                schema.create_table_from_entity(meta::Entity),
                schema.create_table_from_entity(record::Entity),
                schema.create_table_from_entity(history::Entity),
                schema.create_table_from_entity(operation::Entity),
            ] {
                statement.if_not_exists();
                db.execute(backend.build(&statement)).await?;
            }
            meta::Entity::insert(meta::ActiveModel {
                id: Set(1),
                protocol: Set(PROTOCOL_VERSION.into()),
            })
            .on_conflict(OnConflict::column(meta::Column::Id).do_nothing().to_owned())
            .exec_without_returning(&db)
            .await?;
        }
        let protocol = meta::Entity::find_by_id(1)
            .one(&db)
            .await?
            .ok_or_else(|| rule("Initialize the database with ttjcore init"))?;
        if supported_protocol(&protocol.protocol).is_some() {
            crate::migration::ensure_read_indexes(&db).await?;
        } else if !(migrating && protocol.protocol == crate::migration::SOURCE_PROTOCOL) {
            return Err(rule("Unsupported database protocol"));
        }
        let (changes, _) = tokio::sync::broadcast::channel(64);
        Ok(Self {
            db,
            changes,
            home: None,
        })
    }
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.call_with_home(method, params, self.home.as_deref())
            .await
    }
    pub async fn call_with_home(
        &self,
        method: &str,
        params: Value,
        home: Option<&Path>,
    ) -> Result<Value> {
        let effective_home = home.or(self.home.as_deref());
        if !params.is_object() {
            return Err(invalid("params must be an object"));
        }
        if method == "context.get" {
            Engine::allowed(&params, &[])?;
            let mode = match effective_home {
                Some(path) => context::read_mode(path).map_err(|error| rule(error.to_string()))?,
                None => ContextMode::Off,
            };
            return Ok(json!({"context_mode": mode.as_str()}));
        }
        if method == "context.set" {
            Engine::allowed(&params, &["context_mode", "actor", "operation"])?;
            let raw = text(&params, "context_mode")?;
            let mode = ContextMode::parse(&raw).map_err(invalid)?;
            let path = effective_home
                .ok_or_else(|| rule("Core profile home is required to update context_mode"))?;
            context::write_mode(path, mode).map_err(|error| rule(error.to_string()))?;
            return Ok(json!({"context_mode": mode.as_str()}));
        }
        if method == "context.transition" || method == "context.resume" {
            let isolation = if self.db.get_database_backend() == sea_orm::DbBackend::Postgres {
                Some(sea_orm::IsolationLevel::RepeatableRead)
            } else {
                None
            };
            let tx = self.db.begin_with_config(isolation, None).await?;
            let result = if method == "context.transition" {
                reads::context_transition(&tx, &params, effective_home).await?
            } else {
                reads::context_resume(&tx, &params, effective_home).await?
            };
            tx.commit().await?;
            return Ok(result);
        }
        if method == "events.list" || method == "events.wait" {
            return self.events(method, &params).await;
        }
        if method == "rpc.discover" {
            return Ok(discover());
        }
        if reads::is_read(method) {
            let isolation = if self.db.get_database_backend() == sea_orm::DbBackend::Postgres {
                Some(sea_orm::IsolationLevel::RepeatableRead)
            } else {
                None
            };
            let tx = self.db.begin_with_config(isolation, None).await?;
            let result = reads::execute(&tx, method, &params).await?;
            tx.commit().await?;
            return Ok(result);
        }
        if !is_mutation(method) {
            return Err(crate::Error {
                code: -32601,
                message: "Method not found; call rpc.discover".into(),
            });
        }
        let actor = strings(&params, "actor", true)?;
        let reason = match params.get("reason") {
            Some(Value::String(reason)) if !reason.trim().is_empty() => reason.clone(),
            Some(Value::String(_)) | None if method == "task.purge" => "Taskを削除".to_owned(),
            Some(Value::String(_)) | None => String::new(),
            Some(_) => return Err(invalid("reason must be a string")),
        };
        let op = match params.get("operation") {
            Some(_) => text(&params, "operation")?,
            None => uuid::Uuid::new_v4().to_string(),
        };
        let tx = self.db.begin().await?;
        // Taking this write lock first serializes graph edits on both backends.
        meta::Entity::update_many()
            .col_expr(
                meta::Column::Protocol,
                Expr::col(meta::Column::Protocol).into(),
            )
            .filter(meta::Column::Id.eq(1))
            .exec(&tx)
            .await?;
        let request = json!({"method":method,"params":params});
        if let Some(existing) = operation::Entity::find_by_id(&op).one(&tx).await? {
            if existing.request != request {
                return Err(conflict());
            }
            tx.rollback().await?;
            return Ok(self.reclaim_task_space(existing.response).await);
        }
        let mut engine = if matches!(
            method.split_once('.'),
            Some(("finding" | "icons" | "watch", _))
        ) {
            reads::load_registry_mutation(&tx, method, &params).await?
        } else {
            let rows = record::Entity::find().all(&tx).await?;
            let reserved_ids = history::Entity::find()
                .select_only()
                .column(history::Column::Target)
                .distinct()
                .into_tuple::<String>()
                .all(&tx)
                .await?
                .into_iter()
                .collect();
            Engine {
                rows: rows.into_iter().map(|row| (row.id.clone(), row)).collect(),
                reserved_ids,
                changes: vec![],
                actor: vec![],
                reason: String::new(),
                now: String::new(),
            }
        };
        let now = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .map_err(|_| rule("Clock formatting failed"))?;
        engine.actor = actor.clone();
        engine.reason = reason;
        engine.now = now.clone();
        let value = engine.apply(method, &params)?;
        let purged: BTreeSet<_> = engine
            .changes
            .iter()
            .filter(|change| change.row.flags["physical"] == true)
            .map(|change| change.row.id.clone())
            .collect();
        if !purged.is_empty() {
            let kinds: BTreeMap<_, _> = engine
                .changes
                .iter()
                .map(|change| (change.row.id.clone(), change.row.kind.clone()))
                .collect();
            let names: BTreeMap<_, _> = engine
                .changes
                .iter()
                .filter_map(|change| {
                    change
                        .row
                        .body
                        .get("title")
                        .cloned()
                        .map(|name| (change.row.id.clone(), name))
                })
                .collect();
            for event in history::Entity::find()
                .filter(history::Column::Target.is_in(purged.iter().cloned()))
                .all(&tx)
                .await?
            {
                let summarize = |value| {
                    let mut summary = history_summary(value);
                    summary["kind"] = json!(kinds.get(&event.target));
                    if summary["record"].get("title").is_none()
                        && let Some(name) = names.get(&event.target)
                    {
                        summary["record"]["title"] = name.clone();
                    }
                    summary
                };
                let before = event.before.clone().map(summarize);
                let after = event.after.clone().map(summarize);
                let mut model: history::ActiveModel = event.into();
                model.before = Set(before);
                model.after = Set(after);
                model.update(&tx).await?;
            }
            for operation in operation::Entity::find().all(&tx).await? {
                let response = &operation.response["value"];
                let affected = [
                    &operation.request["params"]["id"],
                    &operation.request["params"]["job"],
                    &response["record"]["id"],
                    &response["run"]["record"]["id"],
                    &response["job"]["record"]["id"],
                ]
                .iter()
                .filter_map(|value| value.as_str())
                .any(|id| purged.contains(id));
                if affected {
                    let mut model: operation::ActiveModel = operation.into();
                    model.request = Set(json!({"purged":true}));
                    model.response = Set(json!({"purged":true}));
                    model.update(&tx).await?;
                }
            }
        }
        let mut changed_cursor = None;
        for change in engine.changes {
            let row = change.row;
            let model = record::ActiveModel {
                id: Set(row.id.clone()),
                kind: Set(row.kind.clone()),
                parent: Set(row.parent.clone()),
                body: Set(row.body.clone()),
                revision: Set(row.revision),
                started: Set(row.started),
                deleted: Set(row.deleted),
                active: Set(row.active),
                flags: Set(row.flags.clone()),
            };
            if row.flags["physical"] == true {
                record::Entity::delete_by_id(row.id.clone())
                    .exec(&tx)
                    .await?;
            } else {
                record::Entity::insert(model)
                    .on_conflict(
                        OnConflict::column(record::Column::Id)
                            .update_columns([
                                record::Column::Kind,
                                record::Column::Parent,
                                record::Column::Body,
                                record::Column::Revision,
                                record::Column::Started,
                                record::Column::Deleted,
                                record::Column::Active,
                                record::Column::Flags,
                            ])
                            .to_owned(),
                    )
                    .exec(&tx)
                    .await?;
            }
            let event = history::ActiveModel {
                operation: Set(op.clone()),
                project: Set(change.project),
                target: Set(row.id.clone()),
                event: Set(change.event),
                actor: Set(json!(actor)),
                timestamp: Set(now.clone()),
                reason: Set(engine.reason.clone()),
                revision: Set(row.revision),
                before: Set(change.before),
                after: Set(Some(if row.flags["physical"] == true {
                    history_summary(view(&row))
                } else {
                    history_view(&row)
                })),
                ..Default::default()
            }
            .insert(&tx)
            .await?;
            changed_cursor = Some(event.id);
        }
        let response = json!({"operation":op,"value":value});
        operation::ActiveModel {
            id: Set(op),
            request: Set(request),
            response: Set(response.clone()),
        }
        .insert(&tx)
        .await?;
        tx.commit().await?;
        if let Some(cursor) = changed_cursor {
            let _ = self.changes.send(cursor);
        }
        Ok(self.reclaim_task_space(response).await)
    }
    async fn reclaim_task_space(&self, mut response: Value) -> Value {
        if response["value"]["physical"] == true {
            response["value"]["storage"] =
                if self.db.get_database_backend() == sea_orm::DbBackend::Sqlite {
                    let vacuum = self.db.execute_unprepared("VACUUM").await.is_ok();
                    let checkpoint = if vacuum {
                        self.db
                            .query_one(Statement::from_string(
                                sea_orm::DbBackend::Sqlite,
                                "PRAGMA wal_checkpoint(TRUNCATE)".to_owned(),
                            ))
                            .await
                            .ok()
                            .flatten()
                            .and_then(|row| row.try_get::<i64>("", "busy").ok())
                            == Some(0)
                    } else {
                        false
                    };
                    json!(if vacuum && checkpoint {
                        "reclaimed"
                    } else {
                        "pending"
                    })
                } else {
                    json!("reusable")
                };
        }
        response
    }
}
impl Store {
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<i64> {
        self.changes.subscribe()
    }
    async fn events(&self, method: &str, p: &Value) -> Result<Value> {
        let mut receiver = self.subscribe();
        let after = p
            .get("cursor")
            .map(|v| {
                v.as_i64()
                    .filter(|n| *n >= 0)
                    .ok_or_else(|| invalid("cursor must be a non-negative integer"))
            })
            .transpose()?;
        let project = p.get("project").map(|_| text(p, "project")).transpose()?;
        let timeout = p
            .get("timeout_ms")
            .map(|v| {
                v.as_u64()
                    .filter(|n| *n > 0 && *n <= 25000)
                    .ok_or_else(|| invalid("timeout_ms must be between 1 and 25000"))
            })
            .transpose()?
            .unwrap_or(20000);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(timeout);
        let mut cursor = after;
        loop {
            let tx = self.db.begin().await?;
            let latest = reads::latest_cursor(&tx).await?;
            let after = cursor.unwrap_or(latest);
            if after > latest {
                return Err(invalid("cursor is ahead of this Core history"));
            }
            let mut query = history::Entity::find()
                .filter(history::Column::Id.gt(after))
                .filter(history::Column::Id.lte(latest))
                .order_by_asc(history::Column::Id);
            if let Some(project) = &project {
                query = query.filter(history::Column::Project.eq(project));
            }
            let rows = query.all(&tx).await?;
            tx.commit().await?;
            let events: Vec<_> = rows
                .iter()
                .map(|r| {
                    json!({"id":r.id,"project":r.project,"target":r.target,"event":r.event,
                    "operation":r.operation,"revision":r.revision,"timestamp":r.timestamp,
                    "status":r.after.as_ref().map(|a|a["record"]["status"].clone())})
                })
                .collect();
            let result = json!({"cursor":latest,"events":events});
            if method == "events.list" || !result["events"].as_array().unwrap().is_empty() {
                return Ok(result);
            }
            cursor = Some(latest);
            match tokio::time::timeout_at(deadline, receiver.recv()).await {
                Err(_) => return Ok(result),
                Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => return Ok(result),
                _ => {}
            }
        }
    }
}

fn is_mutation(method: &str) -> bool {
    if matches!(
        method,
        "task.purge"
            | "task.create_one_shot"
            | "document.import"
            | "handoff.set"
            | "handoff.clear"
            | "artifact.create"
            | "artifact.update"
            | "finding.report"
            | "finding.triage"
            | "icons.upsert"
            | "icons.delete"
            | "watch.upsert"
            | "watch.clear"
    ) {
        return true;
    }
    if matches!(
        method,
        "status.set" | "run.start" | "run.finish" | "run.wait" | "job.accept_evidence"
    ) {
        return true;
    }
    let Some((kind, action)) = method.split_once('.') else {
        return false;
    };
    matches!(
        kind,
        "project" | "task" | "ticket" | "job" | "knowledge" | "worker"
    ) && matches!(action, "create" | "update" | "delete")
}
fn timeline(
    project: &str,
    events: &[history::Model],
    rows: &BTreeMap<String, record::Model>,
) -> Value {
    json!(
        events
            .iter()
            .filter(|e| e.project == project)
            .map(|e| json!({
                "id":e.id,"operation":e.operation,"target":e.target,"event":e.event,
                "kind":rows.get(&e.target).map(|row|row.kind.as_str())
                    .or_else(||e.after.as_ref().and_then(|value|value["kind"].as_str()))
                    .or_else(||e.before.as_ref().and_then(|value|value["kind"].as_str())),
                "actor":e.actor,"timestamp":e.timestamp,"reason":e.reason,"revision":e.revision,
                "from":e.before,"to":e.after
            }))
            .collect::<Vec<_>>()
    )
}
pub fn discover() -> Value {
    let mut methods = vec![];
    for kind in [
        "project",
        "task",
        "ticket",
        "job",
        "run",
        "knowledge",
        "worker",
        "artifact",
    ] {
        for action in ["get", "list"] {
            let mut method = json!({"name":format!("{kind}.{action}"),"mutates":false,
                "required":if action=="get" {vec!["id"]} else if kind=="artifact" {vec!["parent"]} else {vec![]}});
            if action == "list" {
                let mut optional = vec![
                    "parent",
                    "project",
                    "include_deleted",
                    "status",
                    "active",
                    "summary",
                    "limit",
                    "cursor",
                ];
                if kind == "artifact" {
                    optional.retain(|key| *key != "parent");
                }
                if kind == "knowledge" {
                    optional.extend(["task", "ticket"]);
                }
                method["optional"] = json!(optional);
            } else {
                method["optional"] = json!(["summary", "include_deleted"]);
            }
            methods.push(method);
        }
        if kind != "run" {
            for action in ["create", "update", "delete"] {
                if kind == "job" && action != "update" || kind == "artifact" && action == "delete" {
                    continue;
                }
                methods.push(json!({"name":format!("{kind}.{action}"),"mutates":true,
                    "required":if action=="create" {if matches!(kind,"task"|"knowledge"|"artifact") {vec!["actor","parent","record"]} else {vec!["actor","record"]}}
                        else if action=="update" {vec!["actor","id","revision","patch"]}
                        else {vec!["actor","id","revision"]}}));
            }
        }
    }
    methods.extend([
        json!({"name":"job.create","mutates":true,"required":["actor","parent","revision","jobs"],"optional":["operation"],"description":"Append one or more ordered Jobs atomically to a non-terminal Ticket; one append operation per Ticket"}),
        json!({"name":"task.create_one_shot","mutates":true,"required":["actor","parent","record","worker"],"optional":["exclusions","permissions","noask","start","operation"],"description":"Create a Task, its Ticket and one Job atomically"}),
        json!({"name":"job.accept_evidence","mutates":true,"required":["actor","id","revision","run","evidence","status"]}),
        json!({"name":"document.export","mutates":false,"required":[],"optional":["project","tickets"]}),
        json!({"name":"document.import","mutates":true,"required":["actor","documents"]}),
        json!({"name":"run.wait","mutates":true,"required":["actor","id","revision","wait"]}),
        json!({"name":"ticket.snapshot","mutates":false,"required":["id"],"optional":["compact","paths"],"description":"Read by Ticket or Job ID with parent Task, latest Run, scoped context (array of strings), and cursor atomically"}),
        json!({"name":"task.purge","mutates":true,"required":["actor","id","revision"],
            "description":"Physically remove a terminal Task and all descendants; retain summary history and Knowledge; reject external Ticket references"}),
        json!({"name":"core.stop","mutates":false,"required":[],"transport":"IPC service control"}),
        json!({"name":"events.list","mutates":false,"required":[]}),
        json!({"name":"events.wait","mutates":false,"required":[]}),
        json!({"name":"events.subscribe","mutates":false,"required":[],"transport":"persistent IPC or rpc stdio bridge"}),
        json!({"name":"project.snapshot","mutates":false,"required":["id"],"optional":["include_timeline","timeline_limit"]}),
        json!({"name":"project.board","mutates":false,"required":["id"]}),
        json!({"name":"ticket.brief","mutates":false,"required":["id"],"optional":["paths","status"]}),
        json!({"name":"timeline.list","mutates":false,"required":["project"],"optional":["limit","before_cursor","paginated","include_deleted"]}),
        json!({"name":"finding.report","mutates":true,"required":["actor","project","kind","summary"],"optional":["detail","paths","fingerprint","tickets","operation"]}),
        json!({"name":"finding.get","mutates":false,"required":["id"]}),
        json!({"name":"finding.list","mutates":false,"required":["project"],"optional":["status","kind","path","limit","cursor"]}),
        json!({"name":"finding.triage","mutates":true,"required":["actor","id","revision","status"],"optional":["reason","tickets","operation"]}),
        json!({"name":"icons.list","mutates":false,"required":[],"optional":["project"]}),
        json!({"name":"icons.upsert","mutates":true,"required":["actor","key","label"],"optional":["project","asset","operation"]}),
        json!({"name":"icons.delete","mutates":true,"required":["actor","key"],"optional":["project","operation"]}),
        json!({"name":"watch.upsert","mutates":true,"required":["actor","project","kind","target"],"optional":["id","url","title","ticket","job","condition","status","meta","operation"]}),
        json!({"name":"watch.list","mutates":false,"required":[],"optional":["project","ticket","kind","active","limit"]}),
        json!({"name":"watch.clear","mutates":true,"required":["actor","id"],"optional":["operation"]}),
        json!({"name":"status.set","mutates":true,"required":["actor","id","revision","status"],"optional":["evidence","result","reason","resume","block","release","resolved","complete_task"]}),
        json!({"name":"handoff.set","mutates":true,"required":["actor","id","revision","content"]}),
        json!({"name":"handoff.clear","mutates":true,"required":["actor","id","revision"]}),
        json!({"name":"run.start","mutates":true,"required":["actor","job","revision"],"optional":["id","retry"]}),
        json!({"name":"run.finish","mutates":true,"required":["actor","id","revision","result"]}),
        json!({"name":"context.get","mutates":false,"required":[],"description":"Read the profile context isolation mode (off, ticket, or job)"}),
        json!({"name":"context.set","mutates":true,"required":["context_mode"],"description":"Persist the profile context isolation mode without restarting Core"}),
        json!({"name":"context.transition","mutates":false,"required":["id"],"optional":["actor"],"description":"Evaluate optional session transition proposal for a completed Job or Ticket"}),
        json!({"name":"context.resume","mutates":false,"required":["id"],"description":"Generate a compact resume prompt and Brief size for a Ticket or Job"}),
    ]);
    json!({"methods":methods,
        "record_fields":{
            "project":{"required":["name"]},
            "task":{"required":["title","criteria"],"parent":"Project ID in params.parent","optional":["deadline","artifacts","status","knowledges"]},
            "worker":{"required":["name"]},
            "ticket":{"required":["task","worker","title","jobs"],"optional":["paths","permissions","noask","exclusions","depends","refs","knowledges","handoff","status"],
                "jobs":"At least one complete Job object on creation; existing IDs and order are fixed","appended":"Set by the one permitted append operation"},
            "job":{"required":["title","criteria"],"optional":["paths","instructions","status","resume"]},
            "knowledge":{"required":["content"],"parent":"Project ID in params.parent","optional":["prev"]},
            "artifact":{"required":["title","kind","uri","summary"],"parent":"Project ID in params.parent","optional":["task","job","prev"]}
        },
        "field_types":{
            "title":"Non-empty string",
            "criteria":"Non-empty array of non-empty strings",
            "actor":"Audit actor identifiers, or [worker] for Ticket and Job execution",
            "depends":"Array of Ticket IDs",
            "knowledges":"Knowledge IDs stored in the same Project; Ticket references alone supply work context",
            "handoff":"Volatile memo stored on the receiving Ticket",
            "deadline":"Timezone-qualified RFC 3339 datetime",
            "id":"wkr-<9 alphanumerics>, or <pj|tsk|tkt|job|run|knw|art>-<6 or 8 alphanumerics>-<positive increment>; generated when omitted.",
            "revision":"Integer returned by the latest read"
        },
        "editable_fields":{
            "project":["name"],"task":["title","criteria","deadline","artifacts","knowledges"],
            "ticket":["depends","refs","handoff","knowledges"],
            "job":["result","evidence","resume"],"artifact":["title","kind","uri","summary","status"],"knowledge":["content","status"],"worker":["name"]
        },
        "display_metadata":{"storage":"Outside TTJ record; returned as wrapper.display",
            "fields":{"summary":"Short string for cards","icon":"User-defined icon key"},
            "write":"Optional display object on create/update; inline Job definitions may include display"},
        "mutation_options":{
        "reason":"History text; required for Task/Job cancellation, Ticket dependency changes, and retiring Knowledge without a replacement",
        "operation":"Caller-generated unique id for safe retries; generated when omitted",
        "revision":"Revision returned by the latest read; required for updates/deletes",
        "result":"Optional result when completing a Task or Job; omission preserves the recorded result",
        "release":"Required true to release an explicit pause",
        "resolved":"Required true to attest that waiting/blocking constraints are resolved"
    }})
}
