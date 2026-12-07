// Managed add-on: a `version` column (default 1) on the tables the API writes, and the
// `revisions` table: one snapshot per API/MCP/Studio/agent save. A preset export lacks some of
// the tables; those are skipped. Registered only on a managed project.

use laravel::db::AnyTransaction;

const VERSIONED: &[&str] = &[
    "posts",
    "pages",
    "services",
    "cases",
    "content_records",
    "categories",
    "tags",
    "comments",
    "settings",
];

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for table in VERSIONED {
        if !tx.schema().has_table(*table).await? || tx.schema().has_column(*table, "version").await? {
            continue;
        }
        tx.schema()
            .alter(*table, |t| {
                t.big_integer("version").default(1);
            })
            .await?;
    }
    tx.schema()
        .create("revisions", |table| {
            table.text("id").primary();
            // resource: entry, term, comment, settings, menu; record_id: the row's id.
            table.text("resource");
            table.text("record_id");
            table.text("kind").default("");
            table.big_integer("version");
            table.text("snapshot").default("{}");
            // author_id: token:<id>, admin or host:<name>; source: api, mcp, admin, studio, agent.
            table.text("author_id");
            table.text("source");
            table.text("reason").default("");
            table.text("created_at");
            table.index(["resource", "record_id"]);
        })
        .await
}
