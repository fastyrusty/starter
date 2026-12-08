// Managed add-on: the product fields a site shows on a service card (a stage badge and two
// call-to-action links), nullable. A site that already has them keeps its columns; a preset export
// without services skips it. Registered only on a managed project.

use laravel::db::Transaction;

const COLUMNS: &[&str] = &[
    "stage",
    "action_label",
    "action_href",
    "secondary_action_label",
    "secondary_action_href",
];

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("services").await? {
        return Ok(());
    }
    for &c in COLUMNS {
        if tx.schema().has_column("services", c).await? {
            continue;
        }
        tx.schema()
            .alter("services", |t| {
                t.text(c).nullable();
            })
            .await?;
    }
    Ok(())
}
