//! The commerce records, `commerce` feature only (off by default): the orders of
//! ui8kit/contract `order.schema.json` with their lines, read only, behind `orders:read`
//! (customer emails are personal data). The tables (`database/commerce`) also hold payments,
//! refunds and entitlements per their schemas; no route writes or lists those yet. Money is in
//! integer minor units, one currency per order. The Go twin is `internal/managed/commerce.go`.

use admin::Row;
use admin::values::Record;
use laravel::db::{self, col};
use serde::Serialize;

use crate::adapter::{List, int, page_of, stamp, stamps, text};

const ORDERS: &str = "commerce_orders";
const LINES: &str = "commerce_order_lines";

const ORDER_STATUSES: &[&str] = &[
    "pending",
    "awaiting_payment",
    "paid",
    "fulfilled",
    "cancelled",
    "refund_pending",
    "refunded",
    "disputed",
];
const CANCEL_REASONS: &[&str] = &[
    "timeout_requested",
    "provider_canceled",
    "buyer",
    "operator",
];
const TAX_MODES: &[&str] = &["inclusive", "exclusive", "exempt", "reverse_charge", "none"];
const SALE_MODELS: &[&str] = &["principal", "agent"];

fn some(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

fn one_of(s: String, known: &[&str]) -> Option<String> {
    known.contains(&s.as_str()).then_some(s)
}

fn code(s: String) -> Option<String> {
    let b = s.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-');
    ok.then_some(s)
}

/// An order line (order.schema.json `$defs/Line`): a snapshot taken when the order was placed.
#[derive(Clone, Debug, Serialize)]
pub struct OrderLine {
    pub id: String,
    pub product_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seller_id: Option<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_title: Option<String>,
    pub quantity: i64,
    pub unit_price_minor: i64,
    pub unit_discount_minor: i64,
    pub total_minor: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax_category: Option<String>,
    pub tax_rate_bp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax_mode: Option<String>,
    pub tax_minor: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sale_model: Option<String>,
    pub commission_minor: i64,
    pub support_months: i64,
}

/// An order (order.schema.json).
#[derive(Clone, Debug, Serialize)]
pub struct Order {
    pub id: String,
    pub number: String,
    pub status: String,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storefront: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_country: Option<String>,
    pub lines: Vec<OrderLine>,
    pub subtotal_minor: i64,
    pub discount_minor: i64,
    pub tax_minor: i64,
    pub total_minor: i64,
    pub tax_display: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terms_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paid_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_reason: Option<String>,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

fn n(rec: &Record, key: &str) -> i64 {
    int(rec, key).unwrap_or(0).max(0)
}

fn line_of(rec: &Record) -> OrderLine {
    let title = text(rec, "title");
    OrderLine {
        id: text(rec, "id"),
        product_id: text(rec, "product_id"),
        offer_id: some(&text(rec, "offer_id")),
        seller_id: some(&text(rec, "seller_id")),
        title: some(&title).unwrap_or_else(|| text(rec, "product_slug")),
        product_slug: some(&text(rec, "product_slug")),
        license_type: code(text(rec, "license_type")),
        license_title: some(&text(rec, "license_title")),
        quantity: n(rec, "quantity").max(1),
        unit_price_minor: n(rec, "unit_price_minor"),
        unit_discount_minor: n(rec, "unit_discount_minor"),
        total_minor: int(rec, "total_minor").unwrap_or(0),
        tax_category: some(&text(rec, "tax_category")),
        tax_rate_bp: n(rec, "tax_rate_bp"),
        tax_mode: one_of(text(rec, "tax_mode"), TAX_MODES),
        tax_minor: n(rec, "tax_minor"),
        sale_model: one_of(text(rec, "sale_model"), SALE_MODELS),
        commission_minor: n(rec, "commission_minor"),
        support_months: n(rec, "support_months"),
    }
}

fn order_of(rec: &Record, lines: Vec<OrderLine>) -> Order {
    let id = text(rec, "id");
    let (created_at, updated_at) = stamps(rec);
    let country = text(rec, "customer_country");
    Order {
        number: some(&text(rec, "number")).unwrap_or_else(|| id.clone()),
        status: one_of(text(rec, "status"), ORDER_STATUSES).unwrap_or_else(|| "pending".into()),
        currency: text(rec, "currency").trim().to_uppercase(),
        customer_id: some(&text(rec, "customer_id")),
        customer_email: some(&text(rec, "customer_email")),
        storefront: some(&text(rec, "storefront")),
        region: some(&text(rec, "region")),
        customer_country: (country.len() == 2 && country.bytes().all(|b| b.is_ascii_uppercase()))
            .then_some(country),
        lines,
        subtotal_minor: int(rec, "subtotal_minor").unwrap_or(0),
        discount_minor: n(rec, "discount_minor"),
        tax_minor: n(rec, "tax_minor"),
        total_minor: int(rec, "total_minor").unwrap_or(0),
        tax_display: one_of(text(rec, "tax_display"), &["inclusive", "exclusive"])
            .unwrap_or_else(|| "inclusive".into()),
        terms_version: some(&text(rec, "terms_version")),
        paid_at: some(&stamp(&text(rec, "paid_at"))),
        cancelled_at: some(&stamp(&text(rec, "cancelled_at"))),
        cancel_reason: one_of(text(rec, "cancel_reason"), CANCEL_REASONS),
        version: int(rec, "version").filter(|v| *v > 0).unwrap_or(1),
        created_at,
        updated_at,
        id,
    }
}

async fn orders_where(id: Option<&str>) -> laravel::Result<Vec<Order>> {
    let mut q = db::table(ORDERS);
    if let Some(id) = id {
        q = q.filter(col("id").eq(id.to_owned()) | col("number").eq(id.to_owned()));
    }
    let rows: Vec<Row> = q
        .order_by(col("created_at").desc())
        .order_by(col("id"))
        .get()
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let lines: Vec<Row> = db::table(LINES)
            .filter(col("order_id").eq(text(&r.0, "id")))
            .order_by(col("position"))
            .order_by(col("id"))
            .get()
            .await?;
        out.push(order_of(
            &r.0,
            lines.iter().map(|l| line_of(&l.0)).collect(),
        ));
    }
    Ok(out)
}

/// The orders, newest first: `status` keeps one status, `customer_email` one customer
/// (case-insensitive), `q` a part of the number.
pub(crate) async fn orders_of(
    status: &str,
    email: &str,
    q: &str,
    page: usize,
    per_page: usize,
) -> laravel::Result<List<Order>> {
    let (email, q) = (email.trim().to_lowercase(), q.trim().to_lowercase());
    let out: Vec<Order> = orders_where(None)
        .await?
        .into_iter()
        .filter(|o| status.is_empty() || o.status == status)
        .filter(|o| {
            email.is_empty()
                || o.customer_email
                    .as_deref()
                    .is_some_and(|e| e.to_lowercase() == email)
        })
        .filter(|o| q.is_empty() || o.number.to_lowercase().contains(&q))
        .collect();
    Ok(page_of(page, per_page, &out))
}

/// One order by id or number.
pub(crate) async fn order(id: &str) -> laravel::Result<Option<Order>> {
    Ok(orders_where(Some(id)).await?.into_iter().next())
}
