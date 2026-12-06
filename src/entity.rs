pub mod record {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "ttj_records")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub kind: String,
        pub parent: Option<String>,
        pub body: Json,
        pub revision: i64,
        pub started: bool,
        pub deleted: bool,
        pub active: bool,
        pub flags: Json,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod history {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "ttj_history")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub operation: String,
        pub project: String,
        pub target: String,
        pub event: String,
        pub actor: Json,
        pub timestamp: String,
        pub reason: String,
        pub revision: i64,
        pub before: Option<Json>,
        pub after: Option<Json>,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod operation {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "ttj_operations")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub request: Json,
        pub response: Json,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod meta {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "ttj_meta")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i32,
        pub protocol: String,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) fn json_text(db: sea_orm::DbBackend, field: &str, path: &str) -> String {
    match db {
        sea_orm::DbBackend::Postgres => format!("({field} #>> '{{{path}}}')"),
        _ => format!("json_extract({field}, '$.{}')", path.replace(',', ".")),
    }
}

pub(crate) fn active_task_status(db: sea_orm::DbBackend) -> String {
    let status = json_text(db, "body", "status");
    format!("COALESCE({status}, '') NOT IN ('completed', 'canceled')")
}

pub(crate) fn physical_task_predicate(db: sea_orm::DbBackend) -> String {
    let kind = json_text(db, "\"after\"", "kind");
    let physical = json_text(db, "\"after\"", "physical");
    format!("event = 'record.deleted' AND {kind} = 'task' AND CAST({physical} AS BOOLEAN) = TRUE")
}
