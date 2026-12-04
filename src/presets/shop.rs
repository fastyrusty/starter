//! Shop preset: categories, products, a session cart and checkout that creates an order
//! (no payment step; plug a provider into `checkout_store`).

use admin::{Action, Column, Field, Filter, Form, Panel, Resource, Row, Table, Widget, choices};
use laravel::db::{self, col};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::{Value, json};

use super::CartLine;
use crate::data::{self, objects};
use crate::site::render;

const PRODUCT_STATUS: &[(&str, &str)] = &[
    ("draft", "Draft"),
    ("active", "Active"),
    ("archived", "Archived"),
];
const ORDER_STATUS: &[(&str, &str)] = &[
    ("new", "New"),
    ("paid", "Paid"),
    ("shipped", "Shipped"),
    ("completed", "Completed"),
    ("cancelled", "Cancelled"),
];
const MAX_QUANTITY: i64 = 99;

/// Saved by the admin "Products" resource.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct ProductInput {
    #[validate(required, max_length(200))]
    pub name: String,
    #[validate(max_length(200))]
    pub slug: Option<String>,
    pub description_md: Option<String>,
    #[validate(required, max_length(20))]
    pub price_cents: String,
    #[validate(required, one_of("USD", "EUR", "GBP", "RUB"))]
    pub currency: String,
    pub stock: Option<String>,
    pub image: Option<String>,
    pub category_id: Option<String>,
    #[validate(required, one_of("draft", "active", "archived"))]
    pub status: String,
    pub attributes_json: Option<String>,
}

/// `POST /cart/add` and `/cart/update`.
#[laravel::input]
#[validate(anyone)]
pub struct CartInput {
    #[validate(required, max_length(26))]
    pub product_id: String,
    #[validate(min_value(0), max_value(99))]
    pub quantity: i64,
}

/// `POST /checkout`.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct CheckoutInput {
    #[validate(required, max_length(120))]
    pub customer_name: String,
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(max_length(40))]
    pub phone: Option<String>,
    #[validate(required, min_length(5), max_length(500))]
    pub address: String,
    #[validate(max_length(1000))]
    pub note: Option<String>,
}

pub fn panel(panel: Panel) -> Panel {
    panel
        .widget(Widget::count("Products", "products"))
        .widget(Widget::stat("New orders", || async {
            Ok(db::table("orders")
                .filter(col("status").eq("new"))
                .count()
                .await?
                .to_string())
        }))
        .widget(Widget::stat("Revenue (USD)", || async {
            let rows: Vec<Row> = db::table("orders")
                .filter(col("status").ne("cancelled") & col("currency").eq("USD"))
                .get()
                .await?;
            Ok(ui::money(
                rows.iter().map(|r| data::int(&r.0, "total_cents")).sum(),
                "USD",
            ))
        }))
        .widget(Widget::stat("Low stock", || async {
            let rows: Vec<Row> = db::table("products")
                .filter(col("status").eq("active"))
                .get()
                .await?;
            Ok(rows
                .iter()
                .filter(|r| data::int(&r.0, "stock") < 5)
                .count()
                .to_string())
        }))
        .resource(
            Resource::table("products")
                .icon("package")
                .group("Shop")
                .sort(1)
                .title("name")
                .public_url("/products/{slug}")
                .input::<ProductInput>()
                .form(
                    Form::new().fields([
                        Field::text("name").required().wide(),
                        Field::slug("slug", "name"),
                        Field::money("price_cents").label("Price").required(),
                        Field::select(
                            "currency",
                            choices(&[
                                ("USD", "USD"),
                                ("EUR", "EUR"),
                                ("GBP", "GBP"),
                                ("RUB", "RUB"),
                            ]),
                        )
                        .required()
                        .default_value("USD"),
                        Field::number("stock").min(0.0).default_value(0),
                        Field::relation("category_id", "product_categories", "name")
                            .label("Category"),
                        Field::image("image"),
                        Field::select("status", choices(PRODUCT_STATUS))
                            .required()
                            .default_value("draft"),
                        Field::markdown("description_md")
                            .label("Description")
                            .wide(),
                        Field::json("attributes_json")
                            .label("Attributes (JSON)")
                            .help("e.g. {\"color\": \"black\"}")
                            .default_value("{}")
                            .wide(),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::image("image").label(""))
                        .column(Column::text("name").sortable().searchable())
                        .column(
                            Column::relation("category_id", "product_categories", "name")
                                .label("Category"),
                        )
                        .column(Column::money("price_cents").label("Price").sortable())
                        .column(Column::number("stock").sortable())
                        .column(
                            Column::badge("status")
                                .tones(&[("active", "success"), ("archived", "warning")]),
                        )
                        .filter(Filter::select("status", choices(PRODUCT_STATUS)))
                        .bulk(Action::set("activate", "Activate", "status", "active"))
                        .bulk(Action::set("archive", "Archive", "status", "archived")),
                ),
        )
        .resource(
            Resource::table("product_categories")
                .label("Category", "Categories")
                .slug("categories")
                .icon("folder")
                .group("Shop")
                .sort(2)
                .title("name")
                .form(
                    Form::new()
                        .fields([Field::text("name").required(), Field::slug("slug", "name")]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::text("slug"))
                        .sort("name", false),
                ),
        )
        .resource(
            Resource::table("orders")
                .icon("cart")
                .group("Shop")
                .sort(3)
                .title("number")
                .form(
                    Form::new().fields([
                        Field::text("number")
                            .required()
                            .help("Generated at checkout"),
                        Field::select("status", choices(ORDER_STATUS))
                            .required()
                            .default_value("new"),
                        Field::text("customer_name").required(),
                        Field::email("email").required(),
                        Field::text("phone"),
                        Field::textarea("address").required().wide(),
                        Field::textarea("note").wide(),
                        Field::money("total_cents").label("Total"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("number").searchable())
                        .column(Column::text("customer_name").label("Customer").searchable())
                        .column(Column::text("email").searchable())
                        .column(Column::money("total_cents").label("Total").sortable())
                        .column(Column::badge("status").tones(&[
                            ("paid", "info"),
                            ("completed", "success"),
                            ("cancelled", "danger"),
                        ]))
                        .column(Column::date("created_at").sortable())
                        .filter(Filter::select("status", choices(ORDER_STATUS)))
                        .bulk(Action::set("shipped", "Mark shipped", "status", "shipped"))
                        .row_action(Action::set("paid", "Mark paid", "status", "paid")),
                ),
        )
        .resource(
            Resource::table("order_items")
                .label("Order item", "Order items")
                .icon("list")
                .group("Shop")
                .sort(4)
                .title("name")
                .read_only()
                .form(Form::new().fields([
                    Field::relation("order_id", "orders", "number").label("Order"),
                    Field::text("name"),
                    Field::money("unit_price_cents").label("Unit price"),
                    Field::number("quantity"),
                ]))
                .columns(
                    Table::new()
                        .column(Column::relation("order_id", "orders", "number").label("Order"))
                        .column(Column::text("name").searchable())
                        .column(Column::money("unit_price_cents").label("Unit price"))
                        .column(Column::number("quantity"))
                        .column(Column::date("created_at").sortable()),
                ),
        )
}

pub fn routes(route: &mut Router) {
    route.get("/", catalog);
    route.get("/products/{slug}", product);
    route.get("/cart", cart);
    route
        .post("/cart/add", cart_add)
        .middleware(Throttle::per_minute(60).bucket("cart"));
    route
        .post("/cart/update", cart_update)
        .middleware(Throttle::per_minute(60).bucket("cart"));
    route.get("/checkout", checkout);
    route
        .post("/checkout", checkout_store)
        .middleware(Throttle::per_minute(10).bucket("checkout"));
    route.get("/orders/{number}", order);
}

fn cart_lines(session: &Session) -> Vec<CartLine> {
    session.get::<Vec<CartLine>>("cart").unwrap_or_default()
}

/// Cart lines joined with active products: (items for the view, total cents, currency).
async fn cart_items(lines: &[CartLine]) -> laravel::Result<(Vec<Value>, i64, String)> {
    let mut items = Vec::new();
    let mut total = 0;
    let mut currency = String::from("USD");
    for line in lines {
        let Some(product) = data::find_by("products", "id", &line.product_id).await? else {
            continue;
        };
        if data::text(&product, "status") != "active" {
            continue;
        }
        let price = data::int(&product, "price_cents");
        currency = data::text(&product, "currency").to_owned();
        total += price * line.quantity;
        items.push(json!({"product": product, "quantity": line.quantity, "line_cents": price * line.quantity}));
    }
    Ok((items, total, currency))
}

pub async fn catalog(request: Request) -> laravel::Result<View> {
    let selected = admin::http::query_pairs(&request)
        .into_iter()
        .find(|(k, _)| k == "category")
        .map(|(_, v)| v);
    let categories: Vec<Row> = db::table("product_categories")
        .order_by(col("name").asc())
        .get()
        .await?;
    let mut query = db::table("products").filter(col("status").eq("active"));
    if let Some(slug) = selected.as_deref().filter(|s| !s.is_empty()) {
        let id = categories
            .iter()
            .find(|c| data::text(&c.0, "slug") == slug)
            .map(|c| data::text(&c.0, "id").to_owned())
            .unwrap_or_default();
        query = query.filter(col("category_id").eq(id));
    }
    let products: Vec<Row> = query.order_by(col("name").asc()).get().await?;
    Ok(render(
        request.session()?,
        "site::shop.catalog",
        "/",
        json!({"products": objects(products), "categories": objects(categories), "selected": selected}),
    ))
}

pub async fn product(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let product = data::find_by("products", "slug", &slug)
        .await?
        .filter(|p| data::text(p, "status") == "active")
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let specs: Value =
        serde_json::from_str(data::text(&product, "attributes_json")).unwrap_or(Value::Null);
    Ok(render(
        &session,
        "site::shop.product",
        "/",
        json!({"product": product, "specs": specs}),
    ))
}

pub async fn cart(session: Session) -> laravel::Result<View> {
    let (items, total, currency) = cart_items(&cart_lines(&session)).await?;
    Ok(render(
        &session,
        "site::shop.cart",
        "/cart",
        json!({"items": items, "total": total, "currency": currency}),
    ))
}

async fn set_quantity(request: &Request, add: bool) -> laravel::Result<()> {
    let input: CartInput = request.validate().await?;
    let product = data::find_by("products", "id", &input.product_id)
        .await?
        .filter(|p| data::text(p, "status") == "active")
        .ok_or_else(|| laravel::abort_with(404, "No such product."))?;
    let session = request.session()?;
    let mut lines = cart_lines(session);
    let current = lines
        .iter()
        .find(|l| l.product_id == input.product_id)
        .map(|l| l.quantity)
        .unwrap_or(0);
    let wanted = if add {
        current + input.quantity.max(1)
    } else {
        input.quantity
    };
    let quantity = wanted.clamp(0, MAX_QUANTITY.min(data::int(&product, "stock")));
    lines.retain(|l| l.product_id != input.product_id);
    if quantity > 0 {
        lines.push(CartLine {
            product_id: input.product_id,
            quantity,
        });
    }
    session.put("cart", &lines);
    Ok(())
}

pub async fn cart_add(request: Request) -> laravel::Result<Redirect> {
    set_quantity(&request, true).await?;
    Ok(Redirect::to("/cart").with("status", "Added to cart."))
}

pub async fn cart_update(request: Request) -> laravel::Result<Redirect> {
    set_quantity(&request, false).await?;
    Ok(Redirect::to("/cart").with("status", "Cart updated."))
}

pub async fn checkout(session: Session) -> laravel::Result<Response> {
    let (items, total, currency) = cart_items(&cart_lines(&session)).await?;
    if items.is_empty() {
        return Ok(Redirect::to("/cart")
            .with("status", "Your cart is empty.")
            .into_response());
    }
    Ok(render(
        &session,
        "site::shop.checkout",
        "/cart",
        json!({"items": items, "total": total, "currency": currency}),
    )
    .into_response())
}

pub async fn checkout_store(request: Request) -> laravel::Result<Redirect> {
    let input: CheckoutInput = request.validate().await?;
    let session = request.session()?;
    let lines = cart_lines(session);
    let id = admin::util::new_id();
    let number = format!("FR-{}", &id[id.len() - 8..]);
    // One transaction: the order, its items and the stock change commit together or not at all.
    let placed =
        db::transaction(async |_tx| place_order(&lines, &id, &number, &input).await).await?;
    if let Err(problem) = placed {
        return Ok(Redirect::to("/cart").with("status", problem));
    }
    let mut placed: Vec<String> = session.get("orders").unwrap_or_default();
    placed.push(number.clone());
    session.put("orders", &placed);
    session.put("cart", Vec::<CartLine>::new());
    Ok(Redirect::to(format!("/orders/{number}"))
        .with("status", "Thank you! Your order has been placed."))
}

/// Check the cart and write the order. Runs inside a transaction. `Ok(Err(message))` means
/// nothing was written and the customer should fix the cart; if a concurrent order took the
/// stock after the check, the transaction fails (409) and rolls everything back.
async fn place_order(
    lines: &[CartLine],
    id: &str,
    number: &str,
    input: &CheckoutInput,
) -> laravel::Result<Result<(), String>> {
    let (items, total, currency) = cart_items(lines).await?;
    if items.is_empty() {
        return Ok(Err("Your cart is empty.".into()));
    }
    if let Some(problem) = cart_problem(&items) {
        return Ok(Err(problem));
    }
    data::insert(
        "orders",
        json!({
            "id": id, "number": number, "customer_name": input.customer_name.trim(), "email": input.email.trim().to_lowercase(),
            "phone": input.phone, "address": input.address.trim(), "note": input.note,
            "status": "new", "total_cents": total, "currency": currency,
        }),
    )
    .await?;
    for item in &items {
        let product = &item["product"];
        let product_id = product["id"].as_str().unwrap_or("").to_owned();
        let quantity = item["quantity"].as_i64().unwrap_or(1);
        data::insert(
            "order_items",
            json!({"order_id": id, "product_id": product_id, "name": product["name"], "unit_price_cents": product["price_cents"], "quantity": quantity}),
        )
        .await?;
        // `stock = stock - n` only where enough is left, so a concurrent order cannot oversell.
        let updated = db::table("products")
            .filter(col("id").eq(product_id) & col("stock").ge(quantity))
            .decrement("stock", quantity)
            .await?;
        if updated != 1 {
            return Err(laravel::abort_with(
                409,
                "Another order just took the last items. Please review your cart and try again.",
            ));
        }
    }
    Ok(Ok(()))
}

/// Why a cart cannot be ordered as it is: mixed currencies or more than is in stock.
fn cart_problem(items: &[Value]) -> Option<String> {
    let currency = |item: &Value| {
        item["product"]["currency"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    };
    if let Some(first) = items.first().map(currency)
        && items.iter().any(|item| currency(item) != first)
    {
        return Some(
            "Products in different currencies cannot be ordered together. Please order them separately."
                .into(),
        );
    }
    for item in items {
        let product = &item["product"];
        let stock = product["stock"].as_i64().unwrap_or(0);
        if item["quantity"].as_i64().unwrap_or(1) > stock {
            let name = product["name"].as_str().unwrap_or("A product");
            return Some(if stock > 0 {
                format!("Only {stock} of \u{201c}{name}\u{201d} left. Please update your cart.")
            } else {
                format!("\u{201c}{name}\u{201d} is out of stock. Please remove it from your cart.")
            });
        }
    }
    None
}

pub async fn order(Params(number): Params<String>, session: Session) -> laravel::Result<View> {
    let placed: Vec<String> = session.get("orders").unwrap_or_default();
    if !placed.contains(&number) {
        return Err(laravel::abort_with(404, "Not found."));
    }
    let order = data::find_by("orders", "number", &number)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let items: Vec<Row> = db::table("order_items")
        .filter(col("order_id").eq(data::text(&order, "id").to_owned()))
        .get()
        .await?;
    Ok(render(
        &session,
        "site::shop.order",
        "/cart",
        json!({"order": order, "items": objects(items)}),
    ))
}

pub async fn seed() -> laravel::Result<()> {
    if data::has_rows("products").await? {
        return Ok(());
    }
    let mut categories = Vec::new();
    for (name, slug) in [
        ("Apparel", "apparel"),
        ("Stickers", "stickers"),
        ("Books", "books"),
    ] {
        categories
            .push(data::insert("product_categories", json!({"name": name, "slug": slug})).await?);
    }
    let products = [
        (
            "Rust crab T-shirt",
            "rust-crab-tshirt",
            0,
            2_500,
            20,
            r#"{"sizes": ["S", "M", "L"], "color": "orange"}"#,
        ),
        (
            "Ferris hoodie",
            "ferris-hoodie",
            0,
            5_900,
            8,
            r#"{"sizes": ["M", "L"], "color": "black"}"#,
        ),
        (
            "Sticker pack",
            "sticker-pack",
            1,
            600,
            100,
            r#"{"count": 12}"#,
        ),
        (
            "SQLite pocket guide",
            "sqlite-pocket-guide",
            2,
            1_900,
            3,
            r#"{"pages": 120}"#,
        ),
    ];
    for (name, slug, category, price, stock, attributes) in products {
        data::insert(
            "products",
            json!({
                "name": name, "slug": slug, "category_id": categories[category], "price_cents": price, "currency": "USD",
                "stock": stock, "status": "active", "attributes_json": attributes,
                "description_md": format!("**{name}**. Demo product, edit it in the admin panel."),
            }),
        )
        .await?;
    }
    Ok(())
}
