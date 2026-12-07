//! `revision.schema.json`: an entry snapshot after a save (or before a delete). The source
//! (api, mcp, studio, agent, admin) and the reason are in `reason` ("updated via mcp").

use admin::Row;
use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;

use crate::ManagedState;
use crate::adapter::{List, has_table, page_of, stamp, text, version_of};
use crate::writes::REVISIONS;

#[derive(Clone, Debug, Serialize)]
pub struct Revision {
    pub id: String,
    pub entry_id: String,
    pub locale: String,
    pub version: i64,
    pub snapshot: Value,
    pub author_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    pub created_at: String,
}

impl ManagedState {
    fn revision_of(&self, row: &Row) -> Revision {
        let rec = &row.0;
        let snapshot = serde_json::from_str::<Value>(&text(rec, "snapshot"))
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
        let mut reason = text(rec, "reason");
        let source = text(rec, "source");
        if !source.is_empty() {
            reason = format!("{reason} via {source}");
        }
        Revision {
            id: text(rec, "id"),
            entry_id: text(rec, "record_id"),
            locale: self.locale.clone(),
            version: version_of(rec),
            snapshot,
            author_id: text(rec, "author_id"),
            reason,
            created_at: stamp(&text(rec, "created_at")),
        }
    }

    /// The entry revisions, newest first (of one entry with `entry_id`).
    pub(crate) async fn revisions_of(
        &self,
        entry_id: &str,
        page: usize,
        per_page: usize,
    ) -> laravel::Result<List<Revision>> {
        if !has_table(REVISIONS).await {
            return Ok(page_of(page, per_page, &Vec::<Revision>::new()));
        }
        let mut query = db::table(REVISIONS)
            .filter(col("resource").eq("entry"))
            .order_by(col("created_at").desc())
            .order_by(col("version").desc())
            .order_by(col("id").desc());
        if !entry_id.is_empty() {
            query = query.filter(col("record_id").eq(entry_id.to_owned()));
        }
        let rows: Vec<Row> = query.get().await?;
        let all: Vec<Revision> = rows.iter().map(|r| self.revision_of(r)).collect();
        Ok(page_of(page, per_page, &all))
    }

    pub(crate) async fn revision(&self, id: &str) -> laravel::Result<Option<Revision>> {
        if !has_table(REVISIONS).await {
            return Ok(None);
        }
        let row: Option<Row> = db::table(REVISIONS)
            .filter(col("resource").eq("entry") & col("id").eq(id.to_owned()))
            .first()
            .await?;
        Ok(row.map(|r| self.revision_of(&r)))
    }
}
