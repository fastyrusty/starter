// Managed add-on, `commerce` feature only: the commerce records of ui8kit/contract managed/v1
// (order.schema.json with its lines, payment, refund and entitlement), money in integer minor
// units (`*_minor`), one currency per record. `commerce_*` names: the shop preset's own `orders`
// table is a different, panel-edited record. Registered only on a managed project built with the
// feature, so a default build never has these tables.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("commerce_orders", |t| {
            t.text("id").primary();
            t.text("number").unique();
            t.text("status").default("pending");
            t.text("currency");
            t.text("customer_id").nullable();
            t.text("customer_email").default("");
            t.text("storefront").default("");
            t.text("region").default("");
            t.text("customer_country").nullable();
            t.big_integer("subtotal_minor").default(0);
            t.big_integer("discount_minor").default(0);
            t.big_integer("tax_minor").default(0);
            t.big_integer("total_minor").default(0);
            t.text("tax_display").default("inclusive");
            t.text("idempotency_key").nullable().unique();
            t.text("terms_version").default("");
            t.text("paid_at").nullable();
            t.text("cancelled_at").nullable();
            t.text("cancel_reason").nullable();
            t.big_integer("version").default(1);
            t.text("created_at");
            t.text("updated_at");
            t.index(["status", "created_at"]).name("commerce_orders_status_index");
        })
        .await?;
    tx.schema()
        .create("commerce_order_lines", |t| {
            t.text("id").primary();
            t.text("order_id");
            t.big_integer("position").default(0);
            t.text("product_id");
            t.text("offer_id").nullable();
            t.text("seller_id").nullable();
            t.text("title");
            t.text("product_slug").default("");
            t.text("license_type").nullable();
            t.text("license_title").default("");
            t.big_integer("quantity").default(1);
            t.big_integer("unit_price_minor").default(0);
            t.big_integer("unit_discount_minor").default(0);
            t.big_integer("total_minor").default(0);
            t.text("tax_category").default("");
            t.big_integer("tax_rate_bp").default(0);
            t.text("tax_mode").nullable();
            t.big_integer("tax_minor").default(0);
            t.text("sale_model").nullable();
            t.big_integer("commission_minor").default(0);
            t.big_integer("support_months").default(0);
            t.foreign(["order_id"]).references("commerce_orders", ["id"]).cascade_on_delete();
            t.index(["order_id"]).name("commerce_order_lines_order_index");
        })
        .await?;
    tx.schema()
        .create("commerce_payments", |t| {
            t.text("id").primary();
            t.text("order_id");
            t.text("provider");
            t.text("method");
            t.text("provider_payment_id").nullable();
            t.text("status").default("created");
            t.big_integer("amount_minor").default(0);
            t.text("currency");
            t.big_integer("attempt").default(1);
            t.text("confirmation_url").nullable();
            t.text("idempotency_key").nullable().unique();
            t.big_integer("version").default(1);
            t.text("created_at");
            t.text("updated_at");
            t.foreign(["order_id"]).references("commerce_orders", ["id"]).cascade_on_delete();
            t.index(["order_id"]).name("commerce_payments_order_index");
        })
        .await?;
    tx.schema()
        .create("commerce_refunds", |t| {
            t.text("id").primary();
            t.text("payment_id");
            t.text("order_id");
            t.text("provider");
            t.text("provider_refund_id").nullable();
            t.text("status").default("pending");
            t.text("reason");
            t.text("note").default("");
            t.big_integer("amount_minor");
            t.text("currency");
            t.text("requested_by").default("");
            t.text("idempotency_key").nullable().unique();
            t.big_integer("version").default(1);
            t.text("created_at");
            t.text("updated_at");
            t.foreign(["payment_id"]).references("commerce_payments", ["id"]).cascade_on_delete();
            t.foreign(["order_id"]).references("commerce_orders", ["id"]).cascade_on_delete();
            t.index(["order_id"]).name("commerce_refunds_order_index");
        })
        .await?;
    tx.schema()
        .create("commerce_entitlements", |t| {
            t.text("id").primary();
            t.text("customer_id");
            t.text("order_id");
            t.text("order_line_id");
            t.text("product_id");
            t.text("offer_id").nullable();
            t.text("license_type").nullable();
            t.text("code").unique();
            t.text("status").default("active");
            t.text("support_until").nullable();
            t.text("granted_at");
            t.big_integer("version").default(1);
            t.text("created_at");
            t.text("updated_at");
            t.foreign(["order_id"]).references("commerce_orders", ["id"]).cascade_on_delete();
            t.foreign(["order_line_id"]).references("commerce_order_lines", ["id"]).cascade_on_delete();
            t.index(["customer_id"]).name("commerce_entitlements_customer_index");
        })
        .await
}
