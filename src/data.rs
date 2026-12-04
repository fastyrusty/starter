//! Small helpers for reading rows as JSON for templates, on top of the `db::table` builder.

use admin::Row;
use admin::store::Source;
use laravel::db::{self, col};
use serde_json::{Map, Value};

pub type Record = Map<String, Value>;

pub fn objects(rows: Vec<Row>) -> Vec<Value> {
    rows.into_iter().map(|row| Value::Object(row.0)).collect()
}

/// Insert a row into `table` (ULID id and timestamps added) and return its id.
pub async fn insert(table: &str, record: Value) -> laravel::Result<String> {
    let record = record.as_object().cloned().unwrap_or_default();
    Source::Table(table.to_owned()).insert(&record, true).await
}

pub async fn find_by(table: &str, column: &str, value: &str) -> laravel::Result<Option<Record>> {
    let row: Option<Row> = db::table(table)
        .filter(col(column).eq(value.to_owned()))
        .first()
        .await?;
    Ok(row.map(|row| row.0))
}

pub fn text<'a>(record: &'a Record, key: &str) -> &'a str {
    record.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn int(record: &Record, key: &str) -> i64 {
    record.get(key).and_then(Value::as_i64).unwrap_or(0)
}

/// Whether the table already has rows (seeders use it to stay idempotent).
pub async fn has_rows(table: &str) -> laravel::Result<bool> {
    Ok(db::table(table).count().await? > 0)
}

/// Move `id` into the group `group_column = group` at `position` (0-based) and renumber
/// the group's `position` column. Used by the kanban board and the CRM pipeline.
pub async fn move_to(
    table: &str,
    id: &str,
    group_column: &str,
    group: &str,
    position: usize,
) -> laravel::Result<()> {
    // One transaction, so two moves at once cannot leave the group half renumbered.
    db::transaction(async |_tx| renumber(table, id, group_column, group, position).await).await
}

/// The group's new order: `id` inserted at `position` (clamped to the end) among the other
/// ids, which keep their order. Nothing is lost or duplicated (property-tested below).
#[must_use]
pub fn reorder(mut others: Vec<String>, id: &str, position: usize) -> Vec<String> {
    others.retain(|other| other != id);
    others.insert(position.min(others.len()), id.to_owned());
    others
}

async fn renumber(
    table: &str,
    id: &str,
    group_column: &str,
    group: &str,
    position: usize,
) -> laravel::Result<()> {
    let rows: Vec<Row> = db::table(table)
        .filter(col(group_column).eq(group.to_owned()) & col("id").ne(id.to_owned()))
        .order_by(col("position").asc())
        .order_by(col("created_at").asc())
        .get()
        .await?;
    let others: Vec<String> = rows
        .into_iter()
        .map(|r| text(&r.0, "id").to_owned())
        .collect();
    let ids = reorder(others, id, position);
    let stamp = admin::util::now();
    for (index, row_id) in ids.iter().enumerate() {
        let mut values = db::Values::new().set("position", index as i64);
        if row_id == id {
            values = values
                .set(group_column, group.to_owned())
                .set("updated_at", stamp.clone());
        }
        db::table(table)
            .filter(col("id").eq(row_id.clone()))
            .update(values)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::reorder;
    use proptest::prelude::*;

    proptest! {
        /// A move loses nothing: every card is still there once, the moved one where asked,
        /// and the others in their old order.
        #[test]
        fn moves_lose_nothing(count in 0..20usize, position in 0..30usize) {
            let others: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
            let ids = reorder(others.clone(), "moved", position);
            prop_assert_eq!(ids.len(), count + 1);
            prop_assert_eq!(ids.iter().filter(|id| *id == "moved").count(), 1);
            prop_assert_eq!(ids.iter().position(|id| id == "moved"), Some(position.min(count)));
            let rest: Vec<String> = ids.into_iter().filter(|id| id != "moved").collect();
            prop_assert_eq!(rest, others);
        }
    }

    #[test]
    fn moving_within_the_group_does_not_duplicate() {
        let ids = reorder(vec!["a".into(), "b".into(), "c".into()], "b", 0);
        assert_eq!(ids, ["b", "a", "c"]);
    }
}
