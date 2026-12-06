use crate::document::{self, Document};
use crate::{Result, conflict, entity::record, invalid, rule};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn text(v: &Value, key: &str) -> Result<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("{key} must be a non-empty string")))
}
pub fn strings(v: &Value, key: &str, required: bool) -> Result<Vec<String>> {
    let Some(value) = v.get(key) else {
        return if required {
            Err(invalid(format!("{key} is required")))
        } else {
            Ok(vec![])
        };
    };
    let array = value
        .as_array()
        .ok_or_else(|| invalid(format!("{key} must be an array")))?;
    let mut out = vec![];
    for value in array {
        let s = value
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| invalid(format!("{key} must contain non-empty strings")))?;
        if out.iter().any(|a| a == s) {
            return Err(invalid(format!("{key} contains duplicates")));
        }
        out.push(s.to_owned());
    }
    if required && out.is_empty() {
        return Err(invalid(format!("{key} must not be empty")));
    }
    Ok(out)
}
pub fn terminal(body: &Value) -> bool {
    matches!(body["status"].as_str(), Some("completed" | "canceled"))
}

pub fn view(row: &record::Model) -> Value {
    view_with_body(row, &row.body)
}

fn view_with_body(row: &record::Model, body: &Value) -> Value {
    let mut constraints = row.flags.clone();
    if let Some(flags) = constraints.as_object_mut() {
        flags.remove("progress");
        flags.remove("display");
        flags.remove("block");
    }
    let mut display = row.flags.get("display").cloned().unwrap_or(json!({}));
    if row.kind == "job" && display["icon"].is_null() {
        display["icon"] = json!(infer_icon_key(
            row.body["title"].as_str().unwrap_or_default()
        ));
    }
    let value = json!({"kind":row.kind,"record":body,"revision":row.revision,"deleted":row.deleted,
        "started":row.started,"active":row.active,"constraints":constraints,
        "display":display});
    value
}
pub fn history_summary(value: Value) -> Value {
    let mut body = serde_json::Map::new();
    for key in ["id", "name", "title", "status", "started", "ended"] {
        if let Some(field) = value["record"].get(key) {
            body.insert(key.into(), field.clone());
        }
    }
    json!({"kind":value["kind"],"record":body,"revision":value["revision"],"deleted":value["deleted"],
        "summary":true,"physical":value["constraints"]["physical"] == true})
}
pub struct Change {
    pub row: record::Model,
    pub before: Option<Value>,
    pub event: String,
    pub project: String,
}
pub struct Engine {
    pub rows: BTreeMap<String, record::Model>,
    pub reserved_ids: BTreeSet<String>,
    pub changes: Vec<Change>,
    pub actor: Vec<String>,
    pub reason: String,
    pub now: String,
}
impl Engine {
    pub fn get(&self, id: &str) -> Result<record::Model> {
        self.rows
            .get(id)
            .filter(|r| !r.deleted)
            .cloned()
            .ok_or_else(|| crate::Error {
                code: -32004,
                message: "Record not found".into(),
            })
    }
    fn raw(&self, id: &str) -> Result<record::Model> {
        self.rows
            .get(id)
            .cloned()
            .ok_or_else(|| rule("Referenced record does not exist"))
    }
    fn expect(&self, p: &Value) -> Result<record::Model> {
        let row = self.get(&text(p, "id")?)?;
        if p["revision"].as_i64() != Some(row.revision) {
            return Err(conflict());
        }
        Ok(row)
    }
    pub fn project(&self, row: &record::Model) -> Result<String> {
        if row.kind == "worker" || row.kind == "icon" && row.parent.is_none() {
            return Ok(String::new());
        }
        let mut current = row.clone();
        for _ in 0..6 {
            if current.kind == "project" {
                return Ok(current.id);
            }
            current = self.raw(
                current
                    .parent
                    .as_deref()
                    .ok_or_else(|| rule("Missing parent"))?,
            )?;
        }
        Err(rule("Invalid hierarchy"))
    }
    fn save(&mut self, mut row: record::Model, event: &str) -> Result<()> {
        let before = self.rows.get(&row.id).map(history_view);
        if let Some(previous) = self.rows.get(&row.id)
            && previous.kind == row.kind
            && previous.parent == row.parent
            && previous.body == row.body
            && previous.started == row.started
            && previous.deleted == row.deleted
            && previous.active == row.active
            && previous.flags == row.flags
        {
            return Ok(());
        }
        let event = if event == "status.changed"
            && before
                .as_ref()
                .is_some_and(|value| value["record"]["status"] == row.body["status"])
        {
            "record.updated"
        } else {
            event
        };
        row.revision = self.rows.get(&row.id).map_or(1, |r| r.revision + 1);
        self.rows.insert(row.id.clone(), row.clone());
        self.changes.push(Change {
            project: self.project(&row)?,
            row,
            before,
            event: event.into(),
        });
        Ok(())
    }
    fn insert(
        &mut self,
        kind: &str,
        parent: Option<String>,
        body: Value,
        display: Value,
    ) -> Result<String> {
        let id = text(&body, "id")?;
        if self.rows.contains_key(&id) {
            return Err(conflict());
        }
        self.save(
            record::Model {
                id: id.clone(),
                kind: kind.into(),
                parent,
                body,
                revision: 0,
                started: false,
                deleted: false,
                active: false,
                flags: json!({"display":display}),
            },
            "record.created",
        )?;
        Ok(id)
    }
    fn parent(&self, row: &record::Model) -> Result<record::Model> {
        self.get(
            row.parent
                .as_deref()
                .ok_or_else(|| rule("Missing parent"))?,
        )
    }
    pub(crate) fn allowed(body: &Value, allowed: &[&str]) -> Result<()> {
        let object = body
            .as_object()
            .ok_or_else(|| invalid("record/patch must be an object"))?;
        if let Some(key) = object.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(invalid(format!(
                "Field {key} is not editable in this operation"
            )));
        }
        Ok(())
    }
    fn validate(kind: &str, body: &Value) -> Result<()> {
        document::check_record(kind, body)
    }
    pub fn record_body(&self, row: &record::Model) -> Value {
        let mut body = row.body.clone();
        let collections: &[(&str, &str)] = match row.kind.as_str() {
            "project" => &[
                ("knowledges", "knowledge"),
                ("tasks", "task"),
                ("artifacts", "artifact"),
                ("findings", "finding"),
            ],
            "ticket" => &[("jobs", "job")],
            "job" => &[("runs", "run")],
            _ => &[],
        };
        for (field, kind) in collections {
            let mut children = self.children(&row.id);
            children.retain(|r| r.kind == *kind && (!r.deleted || row.deleted));
            children.sort_by_key(|r| r.flags["order"].as_u64().unwrap_or(0));
            let items: Vec<_> = children.iter().map(|r| self.record_body(r)).collect();
            if !items.is_empty() {
                body[*field] = json!(items);
            }
        }
        omit_empty_arrays(&mut body);
        body
    }
    pub fn record_view(&self, row: &record::Model) -> Value {
        view_with_body(row, &self.record_body(row))
    }
    pub fn ticket_snapshot(&self, p: &Value) -> Result<Value> {
        let target = self.get(&text(p, "id")?)?;
        let (ticket, job) = match target.kind.as_str() {
            "ticket" => {
                let job = self.current(&target)?;
                (target, job)
            }
            "job" => (self.parent(&target)?, Some(target)),
            _ => return Err(invalid("id must identify a Ticket or Job")),
        };
        let task = self.parent(&ticket)?;
        let run = job.as_ref().and_then(|job| {
            self.children(&job.id)
                .into_iter()
                .filter(|row| row.kind == "run" && !row.deleted)
                .max_by_key(|row| row.flags["order"].as_u64().unwrap_or(0))
        });
        let task_view = self.record_view(&task);
        let mut context = self
            .work_knowledge_rows(&task, Some(&ticket))?
            .into_iter()
            .map(|row| text(&row.body, "content"))
            .collect::<Result<Vec<_>>>()?;
        if let Some(content) = ticket.body["handoff"]["content"].as_str() {
            context.push(content.to_owned());
        }
        if p["compact"] == true {
            let mut ticket_view = view(&ticket);
            ticket_view["record"]["jobs"] = json!(
                self.jobs(&ticket)?
                    .iter()
                    .filter(|row| !row.deleted)
                    .map(job_brief)
                    .collect::<Vec<_>>()
            );
            return Ok(json!({"project":self.project(&ticket)?,"task":task_view,
                "ticket":ticket_view,"job":job.as_ref().map(view),"run":run.as_ref().map(view),
                "context":context}));
        }
        Ok(json!({"project":self.project(&ticket)?,"task":task_view,
            "ticket":self.record_view(&ticket),"job":job.as_ref().map(|row|self.record_view(row)),
            "run":run.as_ref().map(|row|self.record_view(row)),
            "context":context}))
    }
    pub fn work_knowledge(
        &self,
        task: &record::Model,
        ticket: Option<&record::Model>,
    ) -> Result<Vec<Value>> {
        Ok(self
            .work_knowledge_rows(task, ticket)?
            .into_iter()
            .map(view)
            .collect())
    }
    fn work_knowledge_rows(
        &self,
        task: &record::Model,
        ticket: Option<&record::Model>,
    ) -> Result<Vec<&record::Model>> {
        let project = self.project(task)?;
        let references = strings(&ticket.unwrap_or(task).body, "knowledges", false)?;
        Ok(self
            .rows
            .values()
            .filter(|row| {
                row.kind == "knowledge"
                    && !row.deleted
                    && row.parent.as_deref() == Some(project.as_str())
                    && row.body["status"] == "active"
            })
            .filter(|row| references.contains(&row.id))
            .collect())
    }
    fn validate_knowledge_refs(&self, body: &Value, project: &str) -> Result<()> {
        for id in strings(body, "knowledges", false)? {
            let knowledge = self.get(&id)?;
            if knowledge.kind != "knowledge" || knowledge.parent.as_deref() != Some(project) {
                return Err(rule(
                    "knowledges must reference Knowledge in the same Project",
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn children(&self, id: &str) -> Vec<record::Model> {
        self.rows
            .values()
            .filter(|r| r.parent.as_deref() == Some(id))
            .cloned()
            .collect()
    }
    fn descendants(&self, id: &str) -> Vec<record::Model> {
        let mut result = vec![];
        let mut queue = vec![id.to_owned()];
        while let Some(parent) = queue.pop() {
            for child in self.children(&parent) {
                queue.push(child.id.clone());
                result.push(child);
            }
        }
        result
    }
    fn jobs(&self, ticket: &record::Model) -> Result<Vec<record::Model>> {
        let mut jobs = self.children(&ticket.id);
        jobs.retain(|r| r.kind == "job");
        jobs.sort_by_key(|r| r.flags["order"].as_u64().unwrap_or(0));
        Ok(jobs)
    }
    pub(crate) fn current(&self, ticket: &record::Model) -> Result<Option<record::Model>> {
        Ok(self.jobs(ticket)?.into_iter().find(|r| !terminal(&r.body)))
    }
    fn dependencies(&self, ticket: &record::Model) -> Result<(bool, bool)> {
        let mut ready = true;
        let mut blocked = false;
        for id in self.edges(ticket)? {
            let dependency = self.raw(&id)?;
            if dependency.kind != "ticket" {
                return Err(rule("depends must reference Tickets"));
            }
            ready &= dependency.body["status"] == "completed";
            blocked |= dependency.body["status"] == "canceled";
        }
        Ok((ready, blocked))
    }
    fn edges(&self, ticket: &record::Model) -> Result<Vec<String>> {
        if terminal(&ticket.body) {
            return Ok(vec![]);
        }
        let mut edges = strings(&ticket.body, "depends", false)?;
        for job in self.jobs(ticket)?.iter().filter(|j| !terminal(&j.body)) {
            for run in self.children(&job.id) {
                let wait = &run.body["wait"];
                if wait["resolved"].is_null()
                    && let Some(target) = wait["target"]
                        .as_str()
                        .filter(|id| document::is_id_of("ticket", id))
                {
                    edges.push(target.to_owned());
                }
            }
        }
        Ok(edges)
    }
    fn check_cycles(&self) -> Result<()> {
        for ticket in self
            .rows
            .values()
            .filter(|r| r.kind == "ticket" && !r.deleted)
        {
            let mut seen = BTreeSet::new();
            let mut queue = self.edges(ticket)?;
            while let Some(id) = queue.pop() {
                if id == ticket.id {
                    return Err(rule("Ticket dependencies must be acyclic"));
                }
                if !seen.insert(id.clone()) {
                    continue;
                }
                let row = self.raw(&id)?;
                if row.kind != "ticket" {
                    return Err(rule("depends/wait.target must reference Tickets"));
                }
                queue.extend(self.edges(&row)?);
            }
        }
        Ok(())
    }
    fn assign_id(
        &self,
        kind: &str,
        body: &mut Value,
        reserved: &mut BTreeSet<String>,
    ) -> Result<()> {
        self.assign_id_with(kind, body, reserved, || uuid::Uuid::new_v4().as_u128())
    }
    fn assign_id_with(
        &self,
        kind: &str,
        body: &mut Value,
        reserved: &mut BTreeSet<String>,
        mut random: impl FnMut() -> u128,
    ) -> Result<()> {
        if !body.is_object() {
            return Err(invalid("record must be an object"));
        }
        if body.get("id").is_none() {
            let prefix = document::prefix(kind);
            if kind == "worker" {
                loop {
                    let id = format!("wkr-{}", id_series(random(), 9));
                    if !self.rows.contains_key(&id)
                        && !self.reserved_ids.contains(&id)
                        && !reserved.contains(&id)
                    {
                        body["id"] = json!(id);
                        break;
                    }
                }
            } else if let Some(prefix) = prefix {
                let all: Vec<_> = self
                    .rows
                    .keys()
                    .chain(self.reserved_ids.iter())
                    .chain(reserved.iter())
                    .filter(|id| document::is_id_of(kind, id) && id.matches('-').count() == 2)
                    .collect();
                let head = all
                    .first()
                    .map(|id| id.rsplit_once('-').unwrap().0.to_owned())
                    .unwrap_or_else(|| format!("{prefix}-{}", id_series(random(), 8)));
                let previous = all
                    .iter()
                    .filter_map(|id| id.rsplit_once('-'))
                    .filter(|(series, _)| *series == head)
                    .map(|(_, n)| n)
                    .max_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
                    .unwrap_or("0");
                let number = increment(previous);
                body["id"] = json!(format!("{head}-{number}"));
            } else {
                loop {
                    let id = format!("{:032x}", random());
                    if !self.rows.contains_key(&id)
                        && !self.reserved_ids.contains(&id)
                        && !reserved.contains(&id)
                    {
                        body["id"] = json!(id);
                        break;
                    }
                }
            }
        }
        let id = text(body, "id")?;
        if document::prefix(kind).is_some() && !document::is_id_of(kind, &id) {
            return Err(invalid("Invalid TTJ 2.0.0 ID for record kind"));
        }
        if self.rows.contains_key(&id) || self.reserved_ids.contains(&id) || !reserved.insert(id) {
            return Err(conflict());
        }
        Ok(())
    }
    fn display(value: Option<&Value>) -> Result<Value> {
        let value = value.cloned().unwrap_or(json!({}));
        Self::allowed(&value, &["summary", "icon"])?;
        for (key, value) in value.as_object().unwrap() {
            if !value.is_string() || (key == "icon" && value.as_str().unwrap().trim().is_empty()) {
                return Err(invalid(
                    "display values must be strings; icon must be non-empty",
                ));
            }
        }
        Ok(value)
    }
    fn mark_replaced(&mut self, mut old: record::Model) -> Result<()> {
        old.body["status"] = json!("replaced");
        self.save(old, "status.changed")
    }

    fn validate_artifact_refs(&self, body: &Value, field: &str, project: &str) -> Result<()> {
        for id in strings(body, field, false)? {
            let artifact = self.get(&id)?;
            if artifact.kind != "artifact" || artifact.parent.as_deref() != Some(project) {
                return Err(rule(format!(
                    "{field} must reference Artifacts in the same Project"
                )));
            }
        }
        Ok(())
    }

    fn set_evidence(&mut self, job: &mut record::Model, evidence: &Value) -> Result<()> {
        let project = self.project(job)?;
        let items = evidence
            .as_array()
            .ok_or_else(|| invalid("evidence must be an array"))?;
        let mut ids = strings(&job.body, "evidence", false)?;
        for item in items {
            let id = if let Some(id) = item.as_str() {
                id.to_owned()
            } else {
                Self::allowed(item, &["title", "kind", "uri", "summary"])?;
                let mut record = item.clone();
                record["job"] = json!(job.id);
                record["task"] = json!(self.parent(job)?.parent);
                let artifact =
                    self.create("artifact", &json!({"parent":project,"record":record}))?;
                text(&artifact["record"], "id")?
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        job.body["evidence"] = json!(ids);
        self.validate_artifact_refs(&job.body, "evidence", &project)
    }

    pub fn create(&mut self, kind: &str, p: &Value) -> Result<Value> {
        let mut body = p
            .get("record")
            .cloned()
            .ok_or_else(|| invalid("record is required"))?;
        let mut reserved = BTreeSet::new();
        self.assign_id(kind, &mut body, &mut reserved)?;
        let display = Self::display(p.get("display"))?;
        let mut jobs = vec![];
        let parent = match kind {
            "worker" => {
                Self::allowed(&body, &["id", "name"])?;
                None
            }
            "project" => {
                Self::allowed(&body, &["id", "name"])?;
                None
            }
            "task" | "knowledge" | "artifact" => {
                let parent = self.get(&text(p, "parent")?)?;
                if parent.kind != "project" {
                    return Err(rule("Record needs a Project parent"));
                }
                if kind == "task" {
                    Self::allowed(
                        &body,
                        &[
                            "id",
                            "title",
                            "criteria",
                            "deadline",
                            "artifacts",
                            "status",
                            "knowledges",
                        ],
                    )?;
                    initial_status(&mut body)?;
                } else {
                    let allowed: &[&str] = if kind == "knowledge" {
                        &["id", "content", "prev"]
                    } else {
                        &[
                            "id", "title", "kind", "uri", "summary", "task", "job", "prev",
                        ]
                    };
                    Self::allowed(&body, allowed)?;
                    body["status"] = json!("active");
                    if body.get("prev").is_some() {
                        text(&body, "prev")?;
                    }
                    if kind == "artifact" {
                        let task = optional_string(&body, "task")?;
                        if let Some(task) = &task {
                            self.scoped_work(task, "task", &parent.id)?;
                        }
                        if let Some(job) = optional_string(&body, "job")? {
                            let job = self.scoped_work(&job, "job", &parent.id)?;
                            if let Some(task) = task
                                && self.parent(&job)?.parent.as_deref() != Some(&task)
                            {
                                return Err(rule("Artifact Job must belong to its Task"));
                            }
                        }
                    }
                }
                Some(parent.id)
            }
            "ticket" => {
                Self::allowed(
                    &body,
                    &[
                        "id",
                        "task",
                        "worker",
                        "title",
                        "exclusions",
                        "paths",
                        "permissions",
                        "noask",
                        "knowledges",
                        "jobs",
                        "depends",
                        "refs",
                        "handoff",
                        "status",
                    ],
                )?;
                let parent = self.get(&text(&body, "task")?)?;
                if parent.kind != "task" || terminal(&parent.body) {
                    return Err(rule("Ticket needs a non-terminal Task"));
                }
                self.check_worker(&body)?;
                jobs = match body.get("jobs") {
                    None => vec![],
                    Some(value) => self.prepare_jobs(value, &mut reserved)?,
                };
                if jobs.is_empty() {
                    return Err(invalid("Ticket creation requires at least one Job"));
                }
                body["jobs"] = json!(jobs.iter().map(|(job, _)| job).collect::<Vec<_>>());
                initial_status(&mut body)?;
                if body.get("handoff").is_some() {
                    Self::stamp_handoff(&mut body["handoff"], &self.now)?;
                }
                Some(parent.id)
            }
            _ => return Err(rule("Unsupported record creation")),
        };
        Self::validate(kind, &body)?;
        if matches!(kind, "knowledge" | "artifact")
            && let Some(prev) = body["prev"].as_str()
        {
            let old = self.get(prev)?;
            if old.kind != kind || old.parent != parent || old.body["status"] != "active" {
                return Err(rule(
                    "prev must reference an active record of the same kind and Project",
                ));
            }
            self.mark_replaced(old)?;
        }
        if kind == "ticket" {
            body.as_object_mut().unwrap().remove("jobs");
        }
        let id = self.insert(kind, parent, body, display)?;
        if matches!(kind, "task" | "ticket") {
            let row = self.get(&id)?;
            self.validate_knowledge_refs(&row.body, &self.project(&row)?)?;
        }
        if kind == "task" {
            let row = self.get(&id)?;
            self.validate_artifact_refs(&row.body, "artifacts", &self.project(&row)?)?;
        }
        self.insert_jobs(&id, 0, jobs)?;
        self.check_cycles()?;
        self.reconcile()?;
        Ok(self.record_view(&self.get(&id)?))
    }
    fn create_one_shot(&mut self, p: &Value) -> Result<Value> {
        Self::without_run(p)?;
        let worker_id = text(p, "worker")?;
        let task = self.create("task", p)?;
        let record = &task["record"];
        let mut ticket_record = json!({
            "task":record["id"],
            "worker":worker_id,
            "title":record["title"],
            "jobs":[{"title":record["title"],"criteria":record["criteria"]}]
        });
        for field in ["exclusions", "permissions", "noask"] {
            if let Some(value) = p.get(field) {
                ticket_record[field] = value.clone();
            }
        }
        let ticket = self.create("ticket", &json!({"record":ticket_record}))?;
        if p["start"] == true {
            let ticket = self.get(&text(&ticket["record"], "id")?)?;
            self.authorize(&ticket)?;
            let job = self
                .current(&ticket)?
                .ok_or_else(|| rule("No current Job"))?;
            self.set_status_inner(&json!({"id":job.id,"revision":job.revision,"status":"doing"}))?;
            return self.ticket_snapshot(&json!({"id":job.id,"compact":true}));
        }
        Ok(json!({"task":task,"ticket":ticket}))
    }

    fn prepare_jobs(
        &self,
        value: &Value,
        reserved: &mut BTreeSet<String>,
    ) -> Result<Vec<(Value, Value)>> {
        let jobs = value
            .as_array()
            .cloned()
            .ok_or_else(|| invalid("jobs must be an array of Job objects"))?;
        for job in jobs.iter().filter(|job| job.get("id").is_some()) {
            if !reserved.insert(text(job, "id")?) {
                return Err(conflict());
            }
        }
        jobs.into_iter()
            .map(|mut job| {
                if job.get("id").is_some() {
                    reserved.remove(&text(&job, "id")?);
                }
                self.assign_id("job", &mut job, reserved)?;
                let display = job.as_object_mut().unwrap().remove("display");
                Self::allowed(
                    &job,
                    &[
                        "id",
                        "title",
                        "criteria",
                        "instructions",
                        "status",
                        "paths",
                        "resume",
                    ],
                )?;
                initial_status(&mut job)?;
                Self::validate("job", &job)?;
                Ok((job, Self::display(display.as_ref())?))
            })
            .collect()
    }
    fn insert_jobs(
        &mut self,
        ticket_id: &str,
        offset: usize,
        jobs: Vec<(Value, Value)>,
    ) -> Result<()> {
        for (order, (job, display)) in jobs.into_iter().enumerate() {
            let job_id = self.insert("job", Some(ticket_id.to_owned()), job, display)?;
            let mut row = self.get(&job_id)?;
            row.flags["order"] = json!(offset + order);
            self.save(row, "record.updated")?;
        }
        Ok(())
    }
    fn append_jobs(&mut self, p: &Value) -> Result<Value> {
        let mut ticket = self.get(&text(p, "parent")?)?;
        if ticket.kind != "ticket" {
            return Err(rule("Job requires a Ticket parent"));
        }
        self.authorize_change(p, &ticket)?;
        if p["revision"].as_i64() != Some(ticket.revision) {
            return Err(conflict());
        }
        if terminal(&ticket.body) || terminal(&self.parent(&ticket)?.body) {
            return Err(rule(
                "Job can only be added to a non-terminal Ticket and Task",
            ));
        }
        if ticket.body["appended"] == true {
            return Err(rule("This Ticket has already used its append operation"));
        }
        let jobs = self.prepare_jobs(&p["jobs"], &mut BTreeSet::new())?;
        if jobs.is_empty() {
            return Err(invalid("Appending requires at least one Job"));
        }
        let offset = self.jobs(&ticket)?.len();
        self.insert_jobs(&ticket.id, offset, jobs)?;
        let job_views: Vec<_> = self
            .jobs(&ticket)?
            .into_iter()
            .skip(offset)
            .map(|job| self.record_view(&job))
            .collect();
        ticket.body["appended"] = json!(true);
        self.save(ticket, "record.updated")?;
        self.reconcile()?;
        Ok(json!(job_views))
    }
    fn check_worker(&self, body: &Value) -> Result<()> {
        if self.get(&text(body, "worker")?)?.kind != "worker" {
            return Err(rule("Ticket requires a Worker"));
        }
        Ok(())
    }
    fn authorize(&self, ticket: &record::Model) -> Result<()> {
        if self.actor != vec![text(&ticket.body, "worker")?] {
            return Err(rule("Execution requires the Ticket's worker as actor"));
        }
        self.check_worker(&ticket.body)
    }
    fn without_run(p: &Value) -> Result<()> {
        if p.get("run").is_some() {
            return Err(rule("This operation does not accept a Run"));
        }
        Ok(())
    }

    fn authorize_change(&self, p: &Value, target: &record::Model) -> Result<()> {
        if let Some(run) = p.get("run") {
            return self.authorize_run(run, target);
        }
        match target.kind.as_str() {
            "task" => Ok(()),
            "ticket" => self.authorize(target),
            "job" => self.authorize(&self.parent(target)?),
            _ => Err(rule("Unsupported work update")),
        }
    }

    fn stamp_handoff(value: &mut Value, now: &str) -> Result<()> {
        Self::allowed(value, &["content"])?;
        text(value, "content")?;
        value["updated"] = json!(now);
        Ok(())
    }

    fn change_handoff(&mut self, method: &str, p: &Value) -> Result<Value> {
        let mut params = p.clone();
        params["patch"] = if method == "handoff.set" {
            json!({"handoff":{"content":text(p, "content")?}})
        } else {
            json!({"handoff":null})
        };
        self.update("ticket", &params)
    }

    pub fn update(&mut self, kind: &str, p: &Value) -> Result<Value> {
        let mut row = self.expect(p)?;
        if row.kind != kind {
            return Err(invalid("Record kind does not match method"));
        }
        let patch = p.get("patch").ok_or_else(|| invalid("patch is required"))?;
        let allowed: &[&str] = match kind {
            "project" => &["name"],
            "task" => &["title", "criteria", "deadline", "knowledges", "artifacts"],
            "ticket" => &["depends", "refs", "knowledges", "handoff"],
            "job" => &["result", "evidence", "resume"],
            "worker" => &["name"],
            "knowledge" => &["content", "status"],
            "artifact" => &["title", "kind", "uri", "summary", "status"],
            _ => return Err(rule("Runs are updated through run.finish")),
        };
        Self::allowed(patch, allowed)?;
        if terminal(&row.body) {
            return Err(rule("Terminal records cannot be changed"));
        }
        if kind == "ticket" && patch.get("depends").is_some() {
            let depends = strings(patch, "depends", false)?;
            if depends != strings(&row.body, "depends", false)? {
                if row.started {
                    return Err(rule("Dependencies cannot change after execution starts"));
                }
                text(p, "reason")?;
            }
        }
        if matches!(kind, "knowledge" | "artifact") {
            if row.body["status"] != "active" {
                return Err(rule("Replaced records cannot be updated"));
            }
            if let Some(status) = patch.get("status") {
                document::check_knowledge_status(status.as_str())?;
                if kind == "knowledge" && status != "active" {
                    text(p, "reason")?;
                }
            }
        }
        if p.get("display").is_some() {
            let display = Self::display(p.get("display"))?;
            if !row.flags["display"].is_object() {
                row.flags["display"] = json!({});
            }
            for (key, value) in display.as_object().unwrap() {
                row.flags["display"][key] = value.clone();
            }
        }
        if (kind == "task"
            && ["title", "criteria", "deadline", "artifacts", "knowledges"]
                .iter()
                .any(|field| patch.get(field).is_some()))
            || (kind == "ticket" && patch.get("depends").is_some())
        {
            Self::without_run(p)?;
        }
        if matches!(kind, "task" | "ticket" | "job") {
            self.authorize_change(p, &row)?;
        }
        for (key, value) in patch.as_object().unwrap() {
            if value.is_null()
                && matches!(
                    key.as_str(),
                    "deadline" | "resume" | "handoff" | "ended" | "result"
                )
            {
                row.body.as_object_mut().unwrap().remove(key);
            } else {
                row.body[key] = value.clone();
                if key == "handoff" {
                    Self::stamp_handoff(&mut row.body[key], &self.now)?;
                }
            }
        }
        Self::validate(kind, &row.body)?;
        if matches!(kind, "task" | "ticket") && patch.get("knowledges").is_some() {
            self.validate_knowledge_refs(&row.body, &self.project(&row)?)?;
        }
        if kind == "task" && patch.get("artifacts").is_some() {
            self.validate_artifact_refs(&row.body, "artifacts", &self.project(&row)?)?;
        }
        if kind == "job" && patch.get("evidence").is_some() {
            self.validate_artifact_refs(&row.body, "evidence", &self.project(&row)?)?;
        }
        let id = row.id.clone();
        self.save(row, "record.updated")?;
        self.check_cycles()?;
        self.reconcile()?;
        Ok(self.record_view(&self.get(&id)?))
    }
    fn revoke(&mut self, mut run: record::Model) -> Result<()> {
        run.active = false;
        run.flags["stop_requested"] = json!(true);
        run.body["result"] = json!("canceled");
        self.save(run, "execution.stop_requested")
    }
    pub fn delete(&mut self, kind: &str, p: &Value) -> Result<Value> {
        let row = self.expect(p)?;
        if row.kind != kind {
            return Err(invalid("Record kind does not match method"));
        }
        if kind == "job" {
            return Err(rule(
                "Job membership is fixed; delete its terminal Ticket instead",
            ));
        }
        if kind == "run" {
            return Err(rule("Run history cannot be individually deleted"));
        }
        let mut targets = self.descendants(&row.id);
        targets.push(row.clone());
        if targets
            .iter()
            .any(|r| matches!(r.kind.as_str(), "task" | "ticket" | "job") && !terminal(&r.body))
        {
            return Err(rule("Cancel or complete all affected work before deleting"));
        }
        if kind == "knowledge" && row.body["status"] == "active" {
            return Err(rule("Mark Knowledge as replaced before deleting it"));
        }
        if kind == "worker"
            && self
                .rows
                .values()
                .any(|other| other.body["worker"] == row.id)
        {
            return Err(rule("Worker is still referenced"));
        }
        for mut target in targets {
            if target.deleted {
                continue;
            }
            target.deleted = true;
            self.save(target, "record.deleted")?;
        }
        Ok(view(&self.raw(&row.id)?))
    }
    pub fn purge_task(&mut self, p: &Value) -> Result<Value> {
        let row = self
            .rows
            .get(&text(p, "id")?)
            .cloned()
            .ok_or_else(|| crate::Error {
                code: -32004,
                message: "Record not found".into(),
            })?;
        if p["revision"].as_i64() != Some(row.revision) {
            return Err(conflict());
        }
        if row.kind != "task" {
            return Err(invalid("id must identify a Task"));
        }
        let mut targets = self.descendants(&row.id);
        targets.push(row.clone());
        if targets.iter().any(|target| {
            matches!(target.kind.as_str(), "task" | "ticket" | "job") && !terminal(&target.body)
                || target.active
        }) {
            return Err(rule(
                "Complete or cancel the Task and all its work before deleting",
            ));
        }
        let ids: BTreeSet<_> = targets.iter().map(|target| target.id.clone()).collect();
        for other in self
            .rows
            .values()
            .filter(|other| other.kind == "ticket" && !ids.contains(&other.id))
        {
            if strings(&other.body, "depends", false)?
                .iter()
                .any(|id| ids.contains(id))
                || other.body["refs"].as_array().is_some_and(|refs| {
                    refs.iter()
                        .any(|r| r["ticket"].as_str().is_some_and(|id| ids.contains(id)))
                })
                || self.descendants(&other.id).iter().any(|r| {
                    r.body["wait"]["target"]
                        .as_str()
                        .is_some_and(|id| ids.contains(id))
                })
            {
                return Err(rule(
                    "Another Task has a Ticket that references this Task's Tickets",
                ));
            }
        }
        let project = self.project(&row)?;
        let names: BTreeMap<_, _> = targets
            .iter()
            .filter_map(|target| {
                target
                    .body
                    .get("title")
                    .cloned()
                    .map(|name| (target.id.clone(), name))
            })
            .collect();
        for mut target in targets {
            let mut before = history_summary(view(&target));
            if target.kind == "run"
                && let Some(name) = target.parent.as_ref().and_then(|id| names.get(id))
            {
                before["record"]["title"] = name.clone();
            }
            target.revision += 1;
            target.deleted = true;
            target.active = false;
            target.flags = json!({"physical":true});
            target.body = before["record"].clone();
            self.rows.remove(&target.id);
            self.changes.push(Change {
                row: target,
                before: Some(before),
                event: "record.deleted".into(),
                project: project.clone(),
            });
        }
        Ok(json!({"id":row.id,"deleted":true,"physical":true,"records":ids.len()}))
    }
    pub fn set_status(&mut self, p: &Value) -> Result<Value> {
        let row = self.expect(p)?;
        self.authorize_change(p, &row)?;
        if p["complete_task"] != true {
            return self.set_status_inner(p);
        }
        if row.kind != "job" || p["status"] != "completed" {
            return Err(invalid("complete_task requires completing a Job"));
        }
        let ticket = self.parent(&row)?;
        let value = if row.body["status"] == "completed"
            && p.get("evidence").is_none()
            && p.get("result")
                .is_none_or(|result| *result == row.body["result"])
        {
            self.record_view(&row)
        } else {
            self.set_status_inner(p)?
        };
        let task = self.parent(&ticket)?;
        self.set_status_inner(
            &json!({"id":task.id,"revision":task.revision,"status":"completed"}),
        )?;
        Ok(value)
    }
    fn set_status_inner(&mut self, p: &Value) -> Result<Value> {
        let mut row = self.expect(p)?;
        if !matches!(row.kind.as_str(), "task" | "ticket" | "job") {
            return Err(rule("This record has no work status"));
        }
        let target = text(p, "status")?;
        let source = text(&row.body, "status")?;
        if matches!(target.as_str(), "todo" | "doing") {
            let ticket = match row.kind.as_str() {
                "job" => Some(self.parent(&row)?),
                "ticket" => Some(row.clone()),
                _ => None,
            };
            if let Some(ticket) = ticket {
                Self::task_allows_execution(&self.parent(&ticket)?)?;
            }
        }
        Self::allowed(
            p,
            &[
                "actor",
                "id",
                "revision",
                "status",
                "evidence",
                "result",
                "reason",
                "block",
                "resume",
                "release",
                "resolved",
                "criteria_met",
                "complete_task",
                "run",
                "operation",
            ],
        )?;
        if let Some(evidence) = p.get("evidence") {
            if row.kind != "job" || target != "completed" {
                return Err(invalid("evidence requires completing a Job"));
            }
            self.set_evidence(&mut row, evidence)?;
        }
        if p.get("resume").is_some() {
            if row.kind != "job" {
                return Err(invalid("resume belongs to a Job"));
            }
            row.body["resume"] = json!(text(p, "resume")?);
        }
        if (row.kind == "ticket" || row.kind == "job" && target == "completed")
            && p.get("result").is_some()
        {
            row.body["result"] = json!(text(p, "result")?);
        }
        if matches!(row.kind.as_str(), "ticket" | "job") && target == "blocked" {
            let block = text(p, "block")?;
            document::check_block(&target, Some(&block))?;
            row.body["block"] = json!(block);
        } else if p.get("block").is_some() {
            return Err(invalid("block requires a blocked Ticket or Job"));
        }
        if source == target {
            if terminal(&row.body) {
                return Err(rule("Terminal records cannot be changed"));
            }
            if target == "blocked" {
                row.flags["blocked"] = json!(true);
                if let Some(block) = row.body.get("block") {
                    row.flags["block"] = block.clone();
                }
            }
            self.save(row.clone(), "record.updated")?;
            self.reconcile()?;
            return Ok(self.record_view(&self.get(&row.id)?));
        }
        if terminal(&row.body) {
            return Err(rule("Terminal records cannot be reopened"));
        }
        let paths: &[&str] = match source.as_str() {
            "todo" => &["doing", "waiting", "paused", "blocked", "canceled"],
            "doing" => &["waiting", "paused", "blocked", "completed", "canceled"],
            "waiting" => &[
                "todo",
                "doing",
                "paused",
                "blocked",
                "completed",
                "canceled",
            ],
            "paused" => &["todo", "doing", "waiting", "blocked", "canceled"],
            "blocked" => &["todo", "doing", "waiting", "paused", "canceled"],
            _ => &[],
        };
        let ticket_aggregate = row.kind == "ticket"
            && target == "completed"
            && self.jobs(&row)?.iter().all(|j| terminal(&j.body));
        if !paths.contains(&target.as_str()) && !ticket_aggregate {
            return Err(rule("Transition is not permitted"));
        }
        if source == "paused" && target != "canceled" && p["release"] != true {
            return Err(rule("Leaving paused requires release=true"));
        }
        if p["resolved"] == true {
            row.flags["blocked"] = json!(false);
            row.flags.as_object_mut().unwrap().remove("block");

            if target != "waiting" {
                row.flags["waiting"] = json!(false);
            }
        }
        match target.as_str() {
            "todo" | "doing" => {
                if source == "todo" && target == "doing" && !row.started {
                    match row.kind.as_str() {
                        "job" => {
                            self.startable(&row)?;
                            self.mark_ticket_started(self.parent(&row)?)?;
                        }
                        "ticket" => self.mark_ticket_started(row.clone())?,
                        _ => {}
                    }
                    row.started = true;
                }
                if (target == "todo") == row.started {
                    return Err(rule("Use doing for started work, todo for unstarted work"));
                }
                if row.flags["blocked"] == true
                    || row.flags["waiting"] == true
                    || self.pending_wait(&row)
                {
                    return Err(rule("Unresolved constraints remain"));
                }
                if row.kind == "job" {
                    self.ordered(&row)?;
                }
                if row.kind == "ticket" {
                    let (ready, blocked) = self.dependencies(&row)?;
                    if !ready || blocked {
                        return Err(rule("Dependencies are not completed"));
                    }
                    if self.current(&row)?.is_some_and(|j| {
                        matches!(
                            j.body["status"].as_str(),
                            Some("waiting" | "paused" | "blocked")
                        )
                    }) {
                        return Err(rule("Current Job is constrained"));
                    }
                }
            }
            "waiting" => {
                if row.flags["blocked"] == true {
                    return Err(rule("Resolve blocking issues before waiting"));
                }
                let derived = row.kind == "ticket"
                    && (!self.dependencies(&row)?.0
                        || self.current(&row)?.is_some_and(|job| {
                            matches!(job.body["status"].as_str(), Some("waiting" | "paused"))
                                || self.pending_wait(&job)
                        }));
                if !derived {
                    row.flags["waiting"] = json!(true);
                }
            }
            "blocked" => {
                row.flags["blocked"] = json!(true);
                if let Some(block) = row.body.get("block") {
                    row.flags["block"] = block.clone();
                }
            }
            "completed" => {
                if row.kind == "ticket" {
                    if !self.jobs(&row)?.iter().all(|j| terminal(&j.body)) {
                        return Err(rule("Ticket still has non-terminal Jobs"));
                    }
                } else {
                    if p.get("criteria_met").is_some_and(|value| *value != true) {
                        return Err(rule("Completion criteria must be met"));
                    }
                    if row.kind == "task" && p.get("result").is_some() {
                        row.flags["completion_evidence"] = json!(text(p, "result")?);
                    }
                    if row.flags["waiting"] == true
                        || row.flags["blocked"] == true
                        || self.pending_wait(&row)
                    {
                        return Err(rule("Resolve constraints before completing"));
                    }
                    if row.kind == "job" {
                        self.ordered(&row)?;
                        if !row.started {
                            return Err(rule("Unstarted Job cannot complete"));
                        }
                        if self
                            .children(&row.id)
                            .iter()
                            .any(|r| r.kind == "run" && r.active)
                        {
                            return Err(rule("Finish active Runs before completing a Job"));
                        }
                    } else {
                        let tickets: Vec<_> = self
                            .children(&row.id)
                            .into_iter()
                            .filter(|r| r.kind == "ticket")
                            .collect();
                        if tickets.is_empty() || tickets.iter().any(|t| !terminal(&t.body)) {
                            return Err(rule("Task requires at least one Ticket, all terminal"));
                        }
                    }
                }
            }
            "paused" | "canceled" => {
                if target == "canceled" && row.kind != "ticket" {
                    text(p, "reason")?;
                }
                let mut targets = self.descendants(&row.id);
                if row.kind == "job" {
                    targets.extend(self.children(&row.id));
                }
                let mut seen = BTreeSet::new();
                for mut child in targets {
                    if !seen.insert(child.id.clone()) {
                        continue;
                    }
                    if child.kind == "run" && child.active {
                        if target == "canceled" {
                            self.revoke(child)?;
                        } else {
                            child.flags["stop_requested"] = json!(true);
                            self.save(child, "execution.stop_requested")?;
                        }
                    } else if target == "canceled"
                        && matches!(child.kind.as_str(), "task" | "ticket" | "job")
                        && !terminal(&child.body)
                    {
                        child.body["status"] = json!("canceled");
                        child.body.as_object_mut().unwrap().remove("block");
                        if child.kind == "ticket" {
                            child.body["reason"] = json!(self.reason);
                            child.body.as_object_mut().unwrap().remove("handoff");
                        }
                        self.save(child, "status.changed")?;
                    }
                }
            }
            _ => return Err(invalid("Unknown status")),
        }
        if target == "canceled" && row.kind == "job" && p.get("result").is_some() {
            row.body["result"] = json!(text(p, "result")?);
        }
        if target == "canceled" && row.kind == "ticket" {
            row.body["reason"] = json!(text(p, "reason")?);
        }
        if target != "blocked" {
            row.body.as_object_mut().unwrap().remove("block");
        }
        if row.kind == "ticket" && matches!(target.as_str(), "completed" | "canceled") {
            row.body.as_object_mut().unwrap().remove("handoff");
        }
        row.body["status"] = json!(target);
        let id = row.id.clone();
        self.save(row, "status.changed")?;
        self.reconcile()?;
        Ok(self.record_view(&self.get(&id)?))
    }
    fn ordered(&self, job: &record::Model) -> Result<()> {
        let ticket = self.parent(job)?;
        let (ready, blocked) = self.dependencies(&ticket)?;
        if !ready || blocked {
            return Err(rule("Dependencies are not completed"));
        }
        if self.current(&ticket)?.is_none_or(|j| j.id != job.id) {
            return Err(rule("Only the first non-terminal Job may advance"));
        }
        Ok(())
    }
    fn startable(&self, job: &record::Model) -> Result<()> {
        if job.flags["waiting"] == true || job.flags["blocked"] == true || self.pending_wait(job) {
            return Err(rule("Job has unresolved resume constraints"));
        }
        let ticket = self.parent(job)?;
        let task = self.parent(&ticket)?;
        Self::task_allows_execution(&task)?;
        if matches!(
            ticket.body["status"].as_str(),
            Some("paused" | "completed" | "canceled")
        ) {
            return Err(rule("Ticket prevents execution"));
        }
        let (ready, blocked) = self.dependencies(&ticket)?;
        if !ready || blocked {
            return Err(rule("Dependencies are not completed"));
        }
        if ticket.flags["blocked"] == true || ticket.flags["waiting"] == true {
            return Err(rule("Ticket has unresolved constraints"));
        }
        if self.current(&ticket)?.is_none_or(|j| j.id != job.id) {
            return Err(rule("Only the first non-terminal Job may execute"));
        }
        Ok(())
    }
    fn task_allows_execution(task: &record::Model) -> Result<()> {
        if task.body["status"] == "paused" || terminal(&task.body) {
            return Err(rule("Task prevents execution"));
        }
        Ok(())
    }
    fn mark_ticket_started(&mut self, mut ticket: record::Model) -> Result<()> {
        ticket.started = true;
        if ticket.body["status"] == "todo" {
            ticket.body["status"] = json!("doing");
        }
        self.save(ticket.clone(), "status.changed")?;
        let mut task = self.parent(&ticket)?;
        task.started = true;
        if task.body["status"] == "todo" {
            task.body["status"] = json!("doing");
        }
        self.save(task, "status.changed")
    }
    pub fn start_run(&mut self, p: &Value) -> Result<Value> {
        Self::allowed(
            p,
            &[
                "actor",
                "job",
                "revision",
                "id",
                "retry",
                "reason",
                "operation",
            ],
        )?;
        let mut job = self.get(&text(p, "job")?)?;
        if job.kind != "job" || p["revision"].as_i64() != Some(job.revision) {
            return Err(conflict());
        }
        self.startable(&job)?;
        let ticket = self.parent(&job)?;
        if !matches!(job.body["status"].as_str(), Some("todo" | "doing"))
            || !matches!(ticket.body["status"].as_str(), Some("todo" | "doing"))
        {
            return Err(rule("Job and Ticket must be todo or doing"));
        }
        self.authorize(&ticket)?;
        if self
            .jobs(&ticket)?
            .iter()
            .flat_map(|j| self.children(&j.id))
            .any(|r| r.kind == "run" && r.active)
        {
            return Err(rule("A Ticket may have at most one open Run"));
        }
        if p.get("retry").is_some() {
            let previous = self.get(&text(p, "retry")?)?;
            if previous.kind != "run"
                || previous.parent.as_deref() != Some(job.id.as_str())
                || previous.active
            {
                return Err(rule("Retry requires a closed Run of this Job"));
            }
        }
        job.started = true;
        job.body["status"] = json!("doing");
        self.save(job.clone(), "status.changed")?;
        self.mark_ticket_started(ticket)?;
        let mut run_id = json!({});
        if let Some(id) = p.get("id") {
            run_id["id"] = id.clone();
        }
        self.assign_id("run", &mut run_id, &mut BTreeSet::new())?;
        let body = json!({"id":run_id["id"],"started":self.now});
        let id = self.insert("run", Some(job.id.clone()), body, json!({}))?;
        let mut run = self.get(&id)?;
        run.active = true;
        run.flags["order"] = json!(self.children(&job.id).len());
        self.save(run, "run.started")?;
        Ok(
            json!({"run":self.record_view(&self.get(&id)?),"job":self.record_view(&self.get(&job.id)?)}),
        )
    }
    pub fn finish_run(&mut self, p: &Value) -> Result<Value> {
        let mut run = self.expect(p)?;
        self.authorize_run(&json!(run.id), &run)?;
        run.body["result"] = json!(text(p, "result")?);
        run.body["ended"] = json!(self.now);
        run.active = false;
        let id = run.id.clone();
        self.save(run, "run.finished")?;
        Ok(self.record_view(&self.get(&id)?))
    }
    fn authorize_run(&self, value: &Value, target: &record::Model) -> Result<()> {
        let run = self.get(value.as_str().ok_or_else(|| invalid("run must be an ID"))?)?;
        if run.kind != "run" || !run.active || run.body.get("result").is_some() {
            return Err(rule("Run authority has expired"));
        }
        let job = self.parent(&run)?;
        let ticket = self.parent(&job)?;
        let task = self.parent(&ticket)?;
        if ![
            run.id.as_str(),
            job.id.as_str(),
            ticket.id.as_str(),
            task.id.as_str(),
        ]
        .contains(&target.id.as_str())
        {
            return Err(rule("Run does not belong to target"));
        }
        if terminal(&job.body)
            || terminal(&ticket.body)
            || terminal(&task.body)
            || self
                .current(&ticket)?
                .is_none_or(|current| current.id != job.id)
        {
            return Err(rule("Run authority has expired"));
        }
        self.authorize(&ticket)
    }
    pub fn wait_run(&mut self, p: &Value) -> Result<Value> {
        let mut run = self.expect(p)?;
        self.authorize_run(&json!(run.id), &run)?;
        let patch = p
            .get("wait")
            .and_then(Value::as_object)
            .ok_or_else(|| invalid("wait must be a single object"))?;
        if !run.body["wait"].is_object() {
            run.body["wait"] = json!({});
        }
        for (key, value) in patch {
            run.body["wait"][key] = value.clone();
        }
        Self::validate("run", &run.body)?;
        let previous = &self.get(&run.id)?.body["wait"];
        if previous.is_object()
            && previous["resolved"].is_null()
            && (previous["target"] != run.body["wait"]["target"]
                || previous["watch"] != run.body["wait"]["watch"]
                || !run.body["wait"]["resolved"].is_null())
        {
            self.check_wait_completion(previous)?;
        }
        if !run.body["wait"]["resolved"].is_null() {
            self.check_wait_completion(&run.body["wait"])?;
        }
        let id = run.id.clone();
        let job_id = run.parent.clone().unwrap();
        self.save(run, "run.wait_changed")?;
        let mut job = self.get(&job_id)?;
        let pending = self.pending_wait(&job);
        job.flags["waiting"] = json!(pending);
        if pending && matches!(job.body["status"].as_str(), Some("todo" | "doing")) {
            job.body["status"] = json!("waiting");
        }
        self.save(job, "status.changed")?;
        self.check_cycles()?;
        self.reconcile()?;
        Ok(self.record_view(&self.get(&id)?))
    }
    fn check_wait_completion(&self, wait: &Value) -> Result<()> {
        if let Some(target) = wait["target"]
            .as_str()
            .filter(|id| document::is_id_of("ticket", id))
        {
            let ticket = self.raw(target)?;
            if ticket.kind != "ticket" || ticket.body["status"] != "completed" {
                return Err(rule(
                    "Wait target Ticket must have a verified completed record",
                ));
            }
        }
        Ok(())
    }
    fn pending_wait(&self, row: &record::Model) -> bool {
        let job = if row.kind == "job" {
            Some(row.clone())
        } else if row.kind == "ticket" {
            self.current(row).ok().flatten()
        } else {
            None
        };
        job.is_some_and(|job| {
            self.children(&job.id).iter().any(|run| {
                run.kind == "run"
                    && run.body["wait"].is_object()
                    && run.body["wait"]["resolved"].is_null()
            })
        })
    }
    pub fn accept_evidence(&mut self, p: &Value) -> Result<Value> {
        Self::allowed(
            p,
            &[
                "actor",
                "id",
                "revision",
                "run",
                "evidence",
                "status",
                "result",
                "wait_met",
                "criteria_met",
                "reason",
                "operation",
            ],
        )?;
        let proof = &p["run"];
        Self::allowed(proof, &["id", "revision"])?;
        let job = self.expect(p)?;
        if job.kind != "job" || !matches!(job.body["status"].as_str(), Some("waiting" | "doing")) {
            return Err(rule("Evidence requires the current waiting/doing Job"));
        }
        let ticket = self.parent(&job)?;
        let task = self.parent(&ticket)?;
        Self::task_allows_execution(&task)?;
        if terminal(&ticket.body)
            || matches!(ticket.body["status"].as_str(), Some("paused" | "blocked"))
            || self
                .current(&ticket)?
                .is_none_or(|current| current.id != job.id)
        {
            return Err(rule(
                "Ticket/Task constraints prevent evidence-driven advancement",
            ));
        }
        self.authorize(&ticket)?;
        let evidence = p
            .get("evidence")
            .ok_or_else(|| invalid("evidence is required"))?;
        if !evidence.is_array()
            && !evidence
                .as_str()
                .is_some_and(|value| !value.trim().is_empty())
        {
            return Err(invalid(
                "evidence must be a verification description or Artifact array",
            ));
        }
        let mut run = self.get(&text(proof, "id")?)?;
        if run.kind != "run"
            || run.parent.as_deref() != Some(job.id.as_str())
            || run.active
            || run.body.get("result").is_none()
            || self
                .descendants(&ticket.id)
                .iter()
                .any(|row| row.kind == "run" && row.active)
        {
            return Err(rule(
                "Evidence requires a closed Run belonging to the current Job, with no active attempt",
            ));
        }
        if proof["revision"].as_i64() != Some(run.revision) {
            return Err(conflict());
        }
        if run.body["wait"].is_object() && run.body["wait"]["resolved"].is_null() {
            if p["wait_met"] != true {
                return Err(rule(
                    "Wait resolution requires verified wait_met=true evidence",
                ));
            }
            self.check_wait_completion(&run.body["wait"])?;
            run.body["wait"]["resolved"] = json!(self.now);
            run.flags["wait_evidence"] = json!(evidence);
            Self::validate("run", &run.body)?;
            self.save(run.clone(), "run.wait_resolved")?;
        }
        let status = text(p, "status")?;
        if !matches!(status.as_str(), "completed" | "doing" | "todo") {
            return Err(invalid("Evidence status must be completed, doing or todo"));
        }
        let mut transition = json!({"id":job.id,"status":status,"resolved":true});
        if let Some(criteria) = p.get("criteria_met") {
            transition["criteria_met"] = criteria.clone();
        }
        if let Some(result) = p.get("result") {
            transition["result"] = result.clone();
        }
        if evidence.is_array() && status == "completed" {
            transition["evidence"] = evidence.clone();
        }
        let mut job = self.get(&job.id)?;
        job.flags["evidence"] = json!({"source_run":run.id,"verification":evidence});
        self.save(job.clone(), "evidence.accepted")?;
        transition["revision"] = json!(self.get(&job.id)?.revision);
        let result = self.set_status_inner(&transition)?;
        self.check_cycles()?;
        Ok(
            json!({"job":result,"run":self.record_view(&self.get(&run.id)?),"ticket":self.record_view(&self.get(&ticket.id)?)}),
        )
    }
    fn reconcile(&mut self) -> Result<()> {
        let ids: Vec<_> = self
            .rows
            .values()
            .filter(|r| r.kind == "ticket" && !r.deleted)
            .map(|r| r.id.clone())
            .collect();
        for _ in 0..=ids.len() {
            let mut changed = false;
            for id in &ids {
                let mut row = self.get(id)?;
                if terminal(&row.body) {
                    continue;
                }
                let (ready, blocked) = self.dependencies(&row)?;
                let current = self.current(&row)?;
                let status = if current.is_none() && !self.jobs(&row)?.is_empty() {
                    "completed"
                } else if row.body["status"] == "paused" {
                    "paused"
                } else if row.flags["blocked"] == true
                    || blocked
                    || current
                        .as_ref()
                        .is_some_and(|j| j.body["status"] == "blocked")
                {
                    "blocked"
                } else if row.flags["waiting"] == true
                    || current
                        .as_ref()
                        .is_some_and(|j| j.body["status"] == "paused")
                    || !ready
                    || current
                        .as_ref()
                        .is_some_and(|j| j.body["status"] == "waiting")
                {
                    "waiting"
                } else if row.started {
                    "doing"
                } else {
                    "todo"
                };
                let block = if status == "blocked" {
                    if row.flags["blocked"] == true {
                        row.body["block"].as_str().or(row.flags["block"].as_str())
                    } else if blocked {
                        Some("dependency")
                    } else {
                        current.as_ref().and_then(|job| job.body["block"].as_str())
                    }
                    .map(str::to_owned)
                } else {
                    None
                };
                if row.body["status"] != status || row.body["block"].as_str() != block.as_deref() {
                    if terminal(&row.body) {
                        return Err(rule("Terminal Ticket state cannot be reopened"));
                    }
                    if let Some(block) = block {
                        row.body["block"] = json!(block);
                    } else {
                        row.body.as_object_mut().unwrap().remove("block");
                    }
                    if status == "completed" {
                        row.body.as_object_mut().unwrap().remove("handoff");
                    }
                    row.body["status"] = json!(status);
                    self.save(row, "status.changed")?;
                    changed = true;
                }
            }
            if !changed {
                return Ok(());
            }
        }
        Err(rule("Unable to reconcile dependency states"))
    }
    fn restored_guards(
        &self,
        row: &record::Model,
        included: &BTreeSet<String>,
    ) -> Result<(bool, bool, bool)> {
        let started = matches!(row.body["status"].as_str(), Some("doing" | "completed"))
            || self
                .descendants(&row.id)
                .iter()
                .any(|r| r.kind == "run" && included.contains(&r.id));
        let (waiting, blocked) = if row.kind == "ticket" {
            let (ready, dependency_blocked) = self.dependencies(row)?;
            let current = self.current(row)?;
            (
                row.body["status"] == "waiting"
                    && ready
                    && !current.as_ref().is_some_and(|job| {
                        matches!(job.body["status"].as_str(), Some("waiting" | "paused"))
                            || self.pending_wait(job)
                    }),
                row.body["status"] == "blocked"
                    && !dependency_blocked
                    && !current
                        .as_ref()
                        .is_some_and(|job| job.body["status"] == "blocked"),
            )
        } else {
            (
                row.body["status"] == "waiting" || (row.kind == "job" && self.pending_wait(row)),
                row.body["status"] == "blocked",
            )
        };
        Ok((started, waiting, blocked))
    }
    fn validate_open_run(&self, run: &record::Model) -> Result<()> {
        let job = self.parent(run)?;
        let ticket = self.parent(&job)?;
        let task = self.parent(&ticket)?;
        if job.kind != "job"
            || ticket.kind != "ticket"
            || task.kind != "task"
            || terminal(&job.body)
            || terminal(&ticket.body)
            || terminal(&task.body)
            || job.body["status"] == "todo"
            || ticket.body["status"] == "todo"
            || task.body["status"] == "todo"
            || self
                .current(&ticket)?
                .is_none_or(|current| current.id != job.id)
        {
            return Err(rule(
                "An open Run must belong to the current non-terminal Job",
            ));
        }
        self.check_worker(&ticket.body)?;
        for id in strings(&ticket.body, "depends", false)? {
            let dependency = self.raw(&id)?;
            if dependency.kind != "ticket" || dependency.body["status"] != "completed" {
                return Err(rule(
                    "Open Run restoration requires completed prerequisite Tickets",
                ));
            }
        }
        Ok(())
    }
    pub fn export(&self, p: &Value) -> Result<Document> {
        let mut value = json!({"protocol": crate::PROTOCOL_VERSION});
        let project = p.get("project").map(|_| text(p, "project")).transpose()?;
        if let Some(id) = &project {
            let row = self.get(id)?;
            if row.kind != "project" {
                return Err(invalid("project must identify a Project"));
            }
            let mut project = self.record_body(&row);
            if let Some(knowledges) = project.get_mut("knowledges").and_then(Value::as_array_mut) {
                // Deleted Knowledge is excluded from the document.
                let ids: BTreeSet<_> = knowledges
                    .iter()
                    .map(|knowledge| text(knowledge, "id"))
                    .collect::<Result<_>>()?;
                for knowledge in knowledges {
                    if knowledge["prev"]
                        .as_str()
                        .is_some_and(|id| !ids.contains(id))
                    {
                        let fields = knowledge.as_object_mut().unwrap();
                        fields.remove("prev");
                    }
                }
            }
            value["project"] = project;
        }
        let tickets = strings(p, "tickets", false)?;
        let mut bodies = vec![];
        let mut included = BTreeSet::new();
        let mut workers = BTreeSet::new();
        for row in self
            .rows
            .values()
            .filter(|r| r.kind == "ticket" && !r.deleted)
        {
            if project
                .as_ref()
                .is_some_and(|id| self.project(row).ok().as_ref() != Some(id))
            {
                continue;
            }
            if !tickets.is_empty() && !tickets.contains(&row.id) {
                continue;
            }
            included.insert(row.id.clone());
            included.extend(
                self.descendants(&row.id)
                    .iter()
                    .filter(|r| !r.deleted)
                    .map(|r| r.id.clone()),
            );
            workers.insert(text(&row.body, "worker")?);
            bodies.push(self.record_body(row));
        }
        for id in &tickets {
            if self.get(id)?.kind != "ticket" {
                return Err(invalid("tickets must identify Tickets"));
            }
        }
        if let Some(project) = &project {
            included.insert(project.clone());
            included.extend(
                self.children(project)
                    .iter()
                    .filter(|r| !r.deleted && matches!(r.kind.as_str(), "task" | "knowledge"))
                    .map(|r| r.id.clone()),
            );
        }
        for id in &included {
            let row = self.get(id)?;
            if row.kind == "ticket" {
                let dependencies = strings(&row.body, "depends", false)?;
                for dependency in dependencies.into_iter().chain(self.edges(&row)?) {
                    if !included.contains(&dependency) || self.raw(&dependency)?.deleted {
                        return Err(rule(
                            "Export requires all completion dependencies, including deleted prerequisites, to be retained in the document",
                        ));
                    }
                }
            }
            let mut loses_guards = row.kind == "run"
                && row.flags["stop_requested"] == true
                && row.body.get("result").is_none();
            if matches!(row.kind.as_str(), "task" | "ticket" | "job") && !terminal(&row.body) {
                let (started, waiting, blocked) = self.restored_guards(&row, &included)?;
                loses_guards |= row.started != started
                    || (row.flags["waiting"] == true) != waiting
                    || (row.flags["blocked"] == true) != blocked;
            }
            if loses_guards {
                return Err(rule(format!(
                    "Cannot export {} without losing its execution or resume guards; resolve the hidden constraints or restore a representable state first",
                    row.id
                )));
            }
            if row.kind == "run" && row.active {
                self.validate_open_run(&row)?;
            }
        }
        value["tickets"] = json!(bodies);
        if tickets.is_empty() {
            for row in self.rows.values().filter(|r| !r.deleted) {
                if row.kind == "worker" {
                    workers.insert(row.id.clone());
                }
            }
        }
        value["workers"] = json!(
            workers
                .iter()
                .map(|id| self.get(id).map(|r| r.body))
                .collect::<Result<Vec<_>>>()?
        );
        Document::parse(&value)
    }
    pub fn import(&mut self, p: &Value) -> Result<Value> {
        let values = p
            .get("documents")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("documents must be a TTJ document array"))?;
        let document = Document::merge(
            values
                .iter()
                .map(Document::parse)
                .collect::<Result<Vec<_>>>()?,
        )?;
        let mut pending = vec![];
        let mut replacements = vec![];
        for worker in document.workers {
            pending.push(("worker", None, document::to_value(&worker), 0));
        }
        if let Some(mut project) = document.project {
            let tasks = std::mem::take(&mut project.tasks);
            let knowledge = std::mem::take(&mut project.knowledges);
            let artifacts = std::mem::take(&mut project.artifacts);
            let findings = std::mem::take(&mut project.findings);
            pending.push(("project", None, document::to_value(&project), 0));
            for knowledge in knowledge {
                let body = document::to_value(&knowledge);
                if let Some(prev) = &knowledge.prev {
                    replacements.push(prev.clone());
                }
                pending.push(("knowledge", Some(project.id.clone()), body, 0));
            }
            for artifact in artifacts {
                if let Some(prev) = &artifact.prev {
                    replacements.push(prev.clone());
                }
                pending.push((
                    "artifact",
                    Some(project.id.clone()),
                    document::to_value(&artifact),
                    0,
                ));
            }
            for finding in findings {
                pending.push((
                    "finding",
                    Some(project.id.clone()),
                    document::to_value(&finding),
                    0,
                ));
            }
            for task in tasks {
                pending.push((
                    "task",
                    Some(project.id.clone()),
                    document::to_value(&task),
                    0,
                ));
            }
        }
        for mut ticket in document.tickets {
            let jobs = std::mem::take(&mut ticket.jobs);
            pending.push((
                "ticket",
                Some(ticket.task.clone()),
                document::to_value(&ticket),
                0,
            ));
            for (order, mut job) in jobs.into_iter().enumerate() {
                let runs = std::mem::take(&mut job.runs);
                pending.push((
                    "job",
                    Some(ticket.id.clone()),
                    document::to_value(&job),
                    order,
                ));
                for (order, run) in runs.into_iter().enumerate() {
                    pending.push(("run", Some(job.id.clone()), document::to_value(&run), order));
                }
            }
        }
        let mut count = 0;
        for (kind, parent, body, order) in pending {
            let id = text(&body, "id")?;
            if let Some(old) = self.rows.get(&id) {
                if kind == "worker" && !old.deleted && old.kind == kind && old.body == body {
                    continue;
                }
                return Err(conflict());
            }
            if self.reserved_ids.contains(&id) {
                return Err(conflict());
            }
            if let Some(parent) = &parent {
                self.get(parent)?;
            }
            if kind == "ticket" {
                let task = self.get(&text(&body, "task")?)?;
                if task.kind != "task" || (terminal(&task.body) && !terminal(&body)) {
                    return Err(rule("Ticket needs a Task"));
                }
                self.check_worker(&body)?;
            }
            let active = kind == "run" && body.get("result").is_none();
            let started = active || matches!(body["status"].as_str(), Some("doing" | "completed"));
            self.insert(kind, parent, body, json!({}))?;
            let mut row = self.get(&id)?;
            row.active = active;
            row.started = started;
            row.flags["order"] = json!(order);
            if row.kind == "job" || row.kind == "task" {
                row.flags["blocked"] = json!(row.body["status"] == "blocked");
                row.flags["waiting"] = json!(row.body["status"] == "waiting");
            }
            self.save(row, "record.imported")?;
            count += 1;
        }
        // Documents can contain both new replacements and already retired history.
        for prev in replacements {
            let old = self.get(&prev)?;
            if old.body["status"] == "active" {
                self.mark_replaced(old)?;
            }
        }
        let included: BTreeSet<_> = self.rows.keys().cloned().collect();
        let work: Vec<_> = self
            .changes
            .iter()
            .filter(|change| {
                change.event == "record.created"
                    && matches!(change.row.kind.as_str(), "task" | "ticket" | "job")
            })
            .map(|change| change.row.id.clone())
            .collect();
        for id in work {
            let mut row = self.get(&id)?;
            let (started, waiting, blocked) = self.restored_guards(&row, &included)?;
            row.started = started;
            row.flags["waiting"] = json!(waiting);
            row.flags["blocked"] = json!(blocked);
            self.save(row, "record.imported")?;
        }
        let ancestors: Vec<_> = self
            .rows
            .values()
            .filter(|row| {
                !row.deleted
                    && matches!(row.kind.as_str(), "task" | "ticket" | "job")
                    && !row.started
            })
            .cloned()
            .collect();
        for mut row in ancestors {
            if self
                .descendants(&row.id)
                .iter()
                .any(|child| child.kind == "run")
            {
                row.started = true;
                self.save(row, "record.imported")?;
            }
        }
        for run in self
            .rows
            .values()
            .filter(|row| row.kind == "run" && row.active && !row.deleted)
        {
            self.validate_open_run(run)?;
        }
        for ticket in self
            .rows
            .values()
            .filter(|r| r.kind == "ticket" && !r.deleted)
        {
            let body = self.record_body(ticket);
            Self::validate("ticket", &body)?;
            for id in strings(&body, "depends", false)? {
                if self.raw(&id)?.kind != "ticket" {
                    return Err(rule("depends must reference Tickets"));
                }
            }
            self.dependencies(ticket)?;
        }
        for row in self
            .rows
            .values()
            .filter(|row| matches!(row.kind.as_str(), "task" | "ticket") && !row.deleted)
        {
            self.validate_knowledge_refs(&row.body, &self.project(row)?)?;
        }
        for row in self.rows.values().filter(|row| !row.deleted) {
            let field = match row.kind.as_str() {
                "task" => "artifacts",
                "job" => "evidence",
                _ => continue,
            };
            self.validate_artifact_refs(&row.body, field, &self.project(row)?)?;
        }
        self.check_cycles()?;
        Ok(json!({"imported": count}))
    }
    pub fn apply(&mut self, method: &str, p: &Value) -> Result<Value> {
        match method {
            "document.import" => {
                Self::without_run(p)?;
                self.import(p)
            }
            "job.create" => self.append_jobs(p),
            "task.create_one_shot" => self.create_one_shot(p),
            "job.accept_evidence" => self.accept_evidence(p),
            "task.purge" => self.purge_task(p),
            "status.set" => self.set_status(p),
            "run.start" => self.start_run(p),
            "run.finish" => self.finish_run(p),
            "run.wait" => self.wait_run(p),
            "handoff.set" | "handoff.clear" => self.change_handoff(method, p),
            "finding.report" => self.report_finding(p),
            "finding.triage" => self.triage_finding(p),
            "icons.upsert" | "icons.delete" => self.change_icon(method, p),
            "watch.upsert" | "watch.clear" => self.change_watch(method, p),
            _ => {
                let (kind, action) = method
                    .split_once('.')
                    .ok_or_else(|| invalid("Unknown method"))?;
                match action {
                    "create" => self.create(kind, p),
                    "update" => self.update(kind, p),
                    "delete" => self.delete(kind, p),
                    _ => Err(invalid("Unknown mutation")),
                }
            }
        }
    }
}

fn omit_empty_arrays(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.retain(|_, v| !v.as_array().is_some_and(Vec::is_empty));
            for child in object.values_mut() {
                omit_empty_arrays(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                omit_empty_arrays(item);
            }
        }
        _ => {}
    }
}

fn initial_status(body: &mut Value) -> Result<()> {
    if body.get("status").is_some_and(|status| status != "todo") {
        return Err(invalid(
            "New work must start as todo; use status.set or document.import",
        ));
    }
    body["status"] = json!("todo");
    Ok(())
}
fn id_series(mut number: u128, length: usize) -> String {
    let mut series = String::with_capacity(length);
    for _ in 0..length {
        series.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(number % 36) as usize] as char);
        number /= 36;
    }
    series
}

fn increment(number: &str) -> String {
    let mut bytes = number.as_bytes().to_vec();
    for byte in bytes.iter_mut().rev() {
        if *byte < b'9' {
            *byte += 1;
            return String::from_utf8(bytes).unwrap();
        }
        *byte = b'0';
    }
    bytes.insert(0, b'1');
    String::from_utf8(bytes).unwrap()
}

mod extensions;
pub use extensions::infer_icon_key;
use extensions::job_brief;
pub(crate) use extensions::{
    ICON_KEYS, finding_key, history_view, icon_id, normalize_path, one_line, optional_string,
    summary_view, watch_kind,
};
