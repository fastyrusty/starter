use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Preset: blog. Categories, tags, posts, comments.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("categories", |table| {
            id(table);
            table.text("name");
            table.text("slug").unique();
            table.text("description").nullable();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("tags", |table| {
            id(table);
            table.text("name");
            table.text("slug").unique();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("posts", |table| {
            id(table);
            table.text("title");
            table.text("slug").unique();
            table.text("excerpt").nullable();
            table.text("body_md").default("");
            table.text("cover_image").nullable();
            table.text("category_id").nullable();
            table.text("tag_ids").default("[]");
            table.text("author").nullable();
            table.text("status").default("draft");
            table.big_integer("featured").default(0);
            table.text("published_at").nullable();
            timestamps(table);

            table.foreign(["category_id"]).references("categories", ["id"]).null_on_delete();
            table.index(["status", "published_at"]).name("posts_status_published_index");
        })
        .await?;

    tx.schema()
        .create("comments", |table| {
            id(table);
            table.text("post_id");
            table.text("author_name");
            table.text("author_email").nullable();
            table.text("body");
            table.text("status").default("pending");
            timestamps(table);

            table.foreign(["post_id"]).references("posts", ["id"]).cascade_on_delete();
            table.index(["post_id", "status"]).name("comments_post_index");
        })
        .await
}
