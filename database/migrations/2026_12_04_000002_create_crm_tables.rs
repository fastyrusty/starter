use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Preset: crm. Companies, contacts, deals pipeline.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("companies", |table| {
            id(table);
            table.text("name");
            table.text("website").nullable();
            table.text("industry").nullable();
            table.text("notes").nullable();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("contacts", |table| {
            id(table);
            table.text("company_id").nullable();
            table.text("first_name");
            table.text("last_name").default("");
            table.text("email").nullable();
            table.text("phone").nullable();
            table.text("status").default("lead");
            table.text("notes").nullable();
            timestamps(table);

            table.foreign(["company_id"]).references("companies", ["id"]).null_on_delete();
            table.index(["company_id"]).name("contacts_company_index");
        })
        .await?;

    tx.schema()
        .create("deals", |table| {
            id(table);
            table.text("title");
            table.text("company_id").nullable();
            table.text("contact_id").nullable();
            table.big_integer("amount_cents").default(0);
            table.text("currency").default("USD");
            table.text("stage").default("lead");
            table.big_integer("position").default(0);
            table.text("expected_close").nullable();
            timestamps(table);

            table.foreign(["company_id"]).references("companies", ["id"]).null_on_delete();
            table.foreign(["contact_id"]).references("contacts", ["id"]).null_on_delete();
            table.index(["stage", "position"]).name("deals_stage_index");
        })
        .await
}
