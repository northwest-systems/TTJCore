use crate::{
    LEGACY_PROTOCOL, PROTOCOL, Result, document,
    engine::strings,
    entity::{meta, record},
    invalid, rule,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, DatabaseTransaction,
    EntityTrait, QueryFilter, TransactionTrait, sea_query::Expr,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Translates the persisted work records without rebuilding their history or revisions.
pub(crate) async fn prepare(db: &DatabaseConnection) -> Result<(DatabaseTransaction, bool)> {
    let transaction = db.begin().await?;
    let updated = meta::Entity::update_many()
        .col_expr(meta::Column::Protocol, Expr::value(PROTOCOL))
        .filter(meta::Column::Id.eq(1))
        .filter(meta::Column::Protocol.eq(LEGACY_PROTOCOL))
        .exec(&transaction)
        .await?;
    if updated.rows_affected == 0 {
        return Ok((transaction, false));
    }

    let mut rows: BTreeMap<_, _> = record::Entity::find()
        .all(&transaction)
        .await?
        .into_iter()
        .map(|row| (row.id.clone(), row))
        .collect();
    let mut references = Vec::new();
    let mut changed = BTreeSet::new();
    for row in rows.values_mut() {
        let original = row.body.clone();
        if row.kind == "session" {
            row.deleted = true;
            changed.insert(row.id.clone());
            continue;
        }
        if row.kind == "knowledge" {
            references.extend(
                strings(&row.body, "applies_to", false)?
                    .into_iter()
                    .map(|target| (row.id.clone(), target)),
            );
        }
        translate_body(&row.kind, &mut row.body)?;
        if row.kind == "run"
            && let Some(flags) = row.flags.as_object_mut()
            && flags.remove("progress").is_some()
        {
            changed.insert(row.id.clone());
        }
        if row.body != original {
            changed.insert(row.id.clone());
        }
    }
    for (knowledge_id, target_id) in references {
        let knowledge = &rows[&knowledge_id];
        let target = rows.get(&target_id).ok_or_else(|| {
            rule(format!(
                "Knowledge {knowledge_id} references missing work {target_id}"
            ))
        })?;
        let project = match target.kind.as_str() {
            "task" => target.parent.as_deref(),
            "ticket" => target
                .parent
                .as_ref()
                .and_then(|parent| rows.get(parent))
                .filter(|parent| parent.kind == "task")
                .and_then(|parent| parent.parent.as_deref()),
            _ => None,
        };
        if project.is_none() || project != knowledge.parent.as_deref() {
            return Err(rule(format!(
                "Knowledge {knowledge_id} and work {target_id} must belong to the same Project"
            )));
        }
        let target = rows.get_mut(&target_id).unwrap();
        let mut ids = strings(&target.body, "knowledges", false)?;
        if !ids.contains(&knowledge_id) {
            ids.push(knowledge_id);
            target.body["knowledges"] = json!(ids);
            changed.insert(target_id);
        }
    }

    for id in changed {
        let row = &rows[&id];
        if row.kind != "session" {
            document::check_record(&row.kind, &row.body)
                .map_err(|err| rule(format!("Cannot migrate {}: {}", row.id, err.message)))?;
        }
        record::ActiveModel {
            id: Set(id),
            body: Set(row.body.clone()),
            flags: Set(row.flags.clone()),
            deleted: Set(row.deleted),
            ..Default::default()
        }
        .update(&transaction)
        .await?;
    }
    Ok((transaction, true))
}

fn translate_body(kind: &str, body: &mut Value) -> Result<()> {
    let fields = body
        .as_object_mut()
        .ok_or_else(|| invalid("Invalid stored TTJ record"))?;
    if matches!(kind, "task" | "ticket" | "job")
        && let Some(objective) = fields.remove("objective")
    {
        fields.entry("title").or_insert(objective);
    }
    match kind {
        "task" => {
            let legacy = fields.remove("handoff").filter(|value| !value.is_null());
            if legacy.is_some() || fields.contains_key("handoffs") {
                let handoffs = fields.entry("handoffs").or_insert_with(|| json!([]));
                let handoffs = handoffs
                    .as_array_mut()
                    .ok_or_else(|| invalid("Invalid handoffs"))?;
                if let Some(legacy) = legacy {
                    handoffs.insert(0, legacy);
                }
                for handoff in handoffs {
                    handoff
                        .as_object_mut()
                        .ok_or_else(|| invalid("Invalid handoff"))?
                        .remove("session_id");
                }
            }
        }
        "ticket" => {
            fields.remove("session_id");
        }
        "knowledge" => {
            fields.remove("applies_to");
            if let Some(basis) = fields.remove("basis").filter(|value| !value.is_null()) {
                let basis = basis
                    .as_str()
                    .ok_or_else(|| invalid("Invalid Knowledge basis"))?;
                let content = fields
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| invalid("Invalid Knowledge content"))?;
                if !basis.is_empty() {
                    fields.insert(
                        "content".into(),
                        json!(format!("{content}\n\n根拠\n{basis}")),
                    );
                }
            }
        }
        "run" => {
            fields.remove("progress");
            fields.remove("is_command");
        }
        _ => {}
    }
    Ok(())
}
