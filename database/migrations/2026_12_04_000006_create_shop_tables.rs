use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Preset: shop. Categories, products, orders (no real payment).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("product_categories", |table| {
            id(table);
            table.text("name");
            table.text("slug").unique();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("products", |table| {
            id(table);
            table.text("name");
            table.text("slug").unique();
            table.text("description_md").default("");
            table.big_integer("price_cents").default(0);
            table.text("currency").default("USD");
            table.big_integer("stock").default(0);
            table.text("image").nullable();
            table.text("category_id").nullable();
            table.text("status").default("draft");
            table.text("attributes_json").default("{}");
            timestamps(table);

            table.foreign(["category_id"]).references("product_categories", ["id"]).null_on_delete();
            table.index(["status", "category_id"]).name("products_status_index");
        })
        .await?;

    tx.schema()
        .create("orders", |table| {
            id(table);
            table.text("number").unique();
            table.text("customer_name");
            table.text("email");
            table.text("phone").nullable();
            table.text("address");
            table.text("note").nullable();
            table.text("status").default("new");
            table.big_integer("total_cents").default(0);
            table.text("currency").default("USD");
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("order_items", |table| {
            id(table);
            table.text("order_id");
            table.text("product_id").nullable();
            table.text("name");
            table.big_integer("unit_price_cents");
            table.big_integer("quantity");
            timestamps(table);

            table.foreign(["order_id"]).references("orders", ["id"]).cascade_on_delete();
            table.foreign(["product_id"]).references("products", ["id"]).null_on_delete();
            table.index(["order_id"]).name("order_items_order_index");
        })
        .await
}
