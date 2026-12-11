// fasty-admin: the pixel size of an uploaded image (ui8kit/contract media.schema.json `width`,
// `height`), read from the file header on upload; null for files uploaded before or not an image.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for c in ["width", "height"] {
        if tx.schema().has_column("media", c).await? {
            continue;
        }
        tx.schema()
            .alter("media", |t| {
                t.big_integer(c).nullable();
            })
            .await?;
    }
    Ok(())
}
