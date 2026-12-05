use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Preset: corporate. Pages, services, team, cases, contact-form leads.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("pages", |table| {
            id(table);
            table.text("title");
            table.text("slug").unique();
            table.text("body_md").default("");
            table.text("status").default("draft");
            table.big_integer("show_in_nav").default(0);
            table.big_integer("position").default(0);
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("services", |table| {
            id(table);
            table.text("title");
            table.text("slug").unique();
            table.text("summary").nullable();
            table.text("body_md").default("");
            table.text("icon").nullable();
            table.big_integer("price_from_cents").nullable();
            table.big_integer("position").default(0);
            table.text("status").default("published");
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("team_members", |table| {
            id(table);
            table.text("name");
            table.text("role").nullable();
            table.text("bio").nullable();
            table.text("photo").nullable();
            table.text("email").nullable();
            table.big_integer("position").default(0);
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("cases", |table| {
            id(table);
            table.text("title");
            table.text("slug").unique();
            table.text("client").nullable();
            table.text("summary").nullable();
            table.text("body_md").default("");
            table.text("cover_image").nullable();
            table.text("service_id").nullable();
            table.text("status").default("draft");
            table.text("completed_on").nullable();
            timestamps(table);

            table.foreign(["service_id"]).references("services", ["id"]).null_on_delete();
        })
        .await?;

    tx.schema()
        .create("leads", |table| {
            id(table);
            table.text("name");
            table.text("email");
            table.text("phone").nullable();
            table.text("company").nullable();
            table.text("message");
            table.text("status").default("new");
            timestamps(table);

            table.index(["status", "created_at"]).name("leads_status_index");
        })
        .await
}
