//! Corporate preset: pages, services, team, cases and contact-form leads.

use admin::Row;
#[cfg(not(feature = "headless"))]
use admin::{Action, Column, Field, Filter, Form, Panel, Resource, Table, Widget, choices};
use laravel::db::{self, col};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::json;

use crate::data::{self, objects};
use crate::site::render;

#[cfg(not(feature = "headless"))]
const PUBLISH: &[(&str, &str)] = &[("draft", "Draft"), ("published", "Published")];
#[cfg(not(feature = "headless"))]
const LEAD_STATUS: &[(&str, &str)] = &[
    ("new", "New"),
    ("contacted", "Contacted"),
    ("won", "Won"),
    ("lost", "Lost"),
];

// ------------------------------------------------------------------ typed inputs

/// Saved by the admin "Pages" resource.
#[cfg(not(feature = "headless"))]
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct PageInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(160))]
    pub slug: Option<String>,
    pub body_md: Option<String>,
    #[validate(required, one_of("draft", "published"))]
    pub status: String,
    #[serde(default)]
    pub show_in_nav: bool,
    pub position: Option<String>,
}

/// Saved by the admin "Services" resource.
#[cfg(not(feature = "headless"))]
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct ServiceInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(160))]
    pub slug: Option<String>,
    #[validate(max_length(300))]
    pub summary: Option<String>,
    pub body_md: Option<String>,
    #[validate(max_length(40))]
    pub icon: Option<String>,
    pub price_from_cents: Option<String>,
    pub position: Option<String>,
    #[validate(required, one_of("draft", "published"))]
    pub status: String,
}

/// The public contact form; also used by the admin "Leads" resource.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct LeadInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(max_length(40))]
    pub phone: Option<String>,
    #[validate(max_length(160))]
    pub company: Option<String>,
    #[validate(required, min_length(10), max_length(5000))]
    pub message: String,
}

/// The admin "Leads" form: the contact form plus a status.
#[cfg(not(feature = "headless"))]
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct LeadAdminInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(max_length(40))]
    pub phone: Option<String>,
    #[validate(max_length(160))]
    pub company: Option<String>,
    #[validate(required, max_length(5000))]
    pub message: String,
    #[validate(required, one_of("new", "contacted", "won", "lost"))]
    pub status: String,
}

// ------------------------------------------------------------------ admin

/// The admin resources of this preset (not in a `headless` build).
#[cfg(not(feature = "headless"))]
pub fn panel(panel: Panel) -> Panel {
    panel
        .widget(Widget::count("New leads", "leads"))
        .widget(Widget::count("Services", "services"))
        .widget(Widget::count("Cases", "cases"))
        .widget(Widget::count("Team", "team-members"))
        .resource(
            Resource::table("pages")
                .icon("file")
                .group("Site")
                .sort(1)
                .public_url("/p/{slug}")
                .input::<PageInput>()
                .form(
                    Form::new().fields([
                        Field::text("title").required().max_length(160),
                        Field::slug("slug", "title"),
                        Field::markdown("body_md").label("Body").wide(),
                        Field::select("status", choices(PUBLISH))
                            .required()
                            .default_value("draft"),
                        Field::boolean("show_in_nav").label("Show in navigation"),
                        Field::number("position").default_value(0),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("title").sortable().searchable())
                        .column(Column::text("slug"))
                        .column(Column::badge("status").tones(&[("published", "success")]))
                        .column(Column::boolean("show_in_nav").label("In nav"))
                        .column(Column::date("updated_at").sortable())
                        .filter(Filter::select("status", choices(PUBLISH)))
                        .bulk(Action::set("publish", "Publish", "status", "published"))
                        .bulk(Action::set("unpublish", "Unpublish", "status", "draft"))
                        .sort("position", false),
                ),
        )
        .resource(
            Resource::table("services")
                .icon("zap")
                .group("Site")
                .sort(2)
                .public_url("/services/{slug}")
                .input::<ServiceInput>()
                .form(
                    Form::new().fields([
                        Field::text("title").required(),
                        Field::slug("slug", "title"),
                        Field::textarea("summary").max_length(300).wide(),
                        Field::markdown("body_md").label("Body").wide(),
                        Field::text("icon").help("Icon name, e.g. zap, globe, shield, chart"),
                        Field::money("price_from_cents").label("Price from"),
                        Field::number("position").default_value(0),
                        Field::select("status", choices(PUBLISH))
                            .required()
                            .default_value("published"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("title").sortable().searchable())
                        .column(Column::money("price_from_cents").label("From"))
                        .column(Column::badge("status").tones(&[("published", "success")]))
                        .column(Column::number("position").sortable())
                        .sort("position", false),
                ),
        )
        .resource(
            Resource::table("cases")
                .label("Case", "Cases")
                .icon("briefcase")
                .group("Site")
                .sort(3)
                .public_url("/cases/{slug}")
                .form(
                    Form::new().fields([
                        Field::text("title").required(),
                        Field::slug("slug", "title"),
                        Field::text("client"),
                        Field::relation("service_id", "services", "title").label("Service"),
                        Field::textarea("summary").wide(),
                        Field::markdown("body_md").label("Story").wide(),
                        Field::image("cover_image"),
                        Field::date("completed_on"),
                        Field::select("status", choices(PUBLISH))
                            .required()
                            .default_value("draft"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::image("cover_image").label(""))
                        .column(Column::text("title").sortable().searchable())
                        .column(Column::text("client").searchable())
                        .column(
                            Column::relation("service_id", "services", "title").label("Service"),
                        )
                        .column(Column::badge("status").tones(&[("published", "success")]))
                        .column(Column::date("completed_on").sortable())
                        .filter(Filter::select("status", choices(PUBLISH))),
                ),
        )
        .resource(
            Resource::table("team_members")
                .label("Team member", "Team")
                .icon("users")
                .group("Site")
                .sort(4)
                .title("name")
                .form(Form::new().fields([
                    Field::text("name").required(),
                    Field::text("role"),
                    Field::email("email"),
                    Field::image("photo"),
                    Field::textarea("bio").wide(),
                    Field::number("position").default_value(0),
                ]))
                .columns(
                    Table::new()
                        .column(Column::image("photo").label(""))
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::text("role").searchable())
                        .column(Column::number("position").sortable())
                        .sort("position", false),
                ),
        )
        .resource(
            Resource::table("leads")
                .icon("mail")
                .group("Sales")
                .sort(10)
                .title("name")
                .input::<LeadAdminInput>()
                .form(
                    Form::new().fields([
                        Field::text("name").required(),
                        Field::email("email").required(),
                        Field::text("phone"),
                        Field::text("company"),
                        Field::textarea("message").required().wide(),
                        Field::select("status", choices(LEAD_STATUS))
                            .required()
                            .default_value("new"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::text("email").searchable())
                        .column(Column::text("company").searchable())
                        .column(Column::badge("status").tones(&[
                            ("new", "info"),
                            ("won", "success"),
                            ("lost", "danger"),
                        ]))
                        .column(Column::date("created_at").sortable().label("Received"))
                        .filter(Filter::select("status", choices(LEAD_STATUS)))
                        .bulk(Action::set(
                            "contacted",
                            "Mark contacted",
                            "status",
                            "contacted",
                        ))
                        .row_action(Action::set("won", "Mark won", "status", "won")),
                ),
        )
}

// ------------------------------------------------------------------ public

pub fn routes(route: &mut Router) {
    route.get("/", home);
    route.get("/services", services);
    route.get("/services/{slug}", service);
    route.get("/cases", cases);
    route.get("/cases/{slug}", case);
    route.get("/team", team);
    route.get("/contact", contact);
    route
        .post("/contact", contact_store)
        .middleware(Throttle::per_minute(5).bucket("contact"));
    route.get("/p/{slug}", page);
}

async fn published(table: &str, order: &str) -> laravel::Result<Vec<serde_json::Value>> {
    let rows: Vec<Row> = db::table(table)
        .filter(col("status").eq("published"))
        .order_by(col(order).asc())
        .get()
        .await?;
    Ok(objects(rows))
}

async fn nav_pages() -> laravel::Result<Vec<serde_json::Value>> {
    let rows: Vec<Row> = db::table("pages")
        .filter(col("status").eq("published") & col("show_in_nav").eq(1))
        .order_by(col("position").asc())
        .get()
        .await?;
    Ok(objects(rows))
}

async fn team_rows() -> laravel::Result<Vec<serde_json::Value>> {
    let rows: Vec<Row> = db::table("team_members")
        .order_by(col("position").asc())
        .get()
        .await?;
    Ok(objects(rows))
}

pub async fn home(session: Session) -> laravel::Result<View> {
    let services = published("services", "position").await?;
    let mut cases = published("cases", "completed_on").await?;
    cases.reverse();
    cases.truncate(3);
    let team = team_rows().await?;
    let pages = nav_pages().await?;
    Ok(render(
        &session,
        "site::corporate.home",
        "/",
        json!({"services": services, "cases": cases, "team": team, "pages": pages}),
    ))
}

pub async fn services(session: Session) -> laravel::Result<View> {
    let services = published("services", "position").await?;
    Ok(render(
        &session,
        "site::corporate.services",
        "/services",
        json!({"services": services}),
    ))
}

async fn published_by_slug(table: &str, slug: &str) -> laravel::Result<data::Record> {
    data::find_by(table, "slug", slug)
        .await?
        .filter(|r| data::text(r, "status") == "published")
        .ok_or_else(|| laravel::abort_with(404, "Not found."))
}

pub async fn service(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let service = published_by_slug("services", &slug).await?;
    let rows: Vec<Row> = db::table("cases")
        .filter(
            col("status").eq("published")
                & col("service_id").eq(data::text(&service, "id").to_owned()),
        )
        .get()
        .await?;
    Ok(render(
        &session,
        "site::corporate.service",
        "/services",
        json!({"service": service, "cases": objects(rows)}),
    ))
}

pub async fn cases(session: Session) -> laravel::Result<View> {
    let mut cases = published("cases", "completed_on").await?;
    cases.reverse();
    Ok(render(
        &session,
        "site::corporate.cases",
        "/cases",
        json!({"cases": cases}),
    ))
}

pub async fn case(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let case = published_by_slug("cases", &slug).await?;
    Ok(render(
        &session,
        "site::corporate.case",
        "/cases",
        json!({"case": case}),
    ))
}

pub async fn team(session: Session) -> laravel::Result<View> {
    Ok(render(
        &session,
        "site::corporate.team",
        "/team",
        json!({"team": team_rows().await?}),
    ))
}

pub async fn page(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let page = published_by_slug("pages", &slug).await?;
    Ok(render(
        &session,
        "site::corporate.page",
        &format!("/p/{slug}"),
        json!({"page": page}),
    ))
}

pub async fn contact(session: Session) -> laravel::Result<View> {
    Ok(render(
        &session,
        "site::corporate.contact",
        "/contact",
        json!({}),
    ))
}

pub async fn contact_store(request: Request) -> laravel::Result<Redirect> {
    let lead: LeadInput = request.validate().await?;
    data::insert(
        "leads",
        json!({
            "name": lead.name.trim(),
            "email": lead.email.trim().to_lowercase(),
            "phone": lead.phone,
            "company": lead.company,
            "message": lead.message.trim(),
            "status": "new",
        }),
    )
    .await?;
    Ok(Redirect::to("/contact").with(
        "status",
        "Thanks! We will get back to you within one business day.",
    ))
}

// ------------------------------------------------------------------ seed

pub async fn seed() -> laravel::Result<()> {
    if data::has_rows("services").await? {
        return Ok(());
    }
    let services = [
        (
            "Web design",
            "web-design",
            "globe",
            "Clear, fast interfaces built on a design system.",
            150_000,
        ),
        (
            "Development",
            "development",
            "zap",
            "Rust and Go backends, single-binary deploys.",
            300_000,
        ),
        (
            "Security audit",
            "security-audit",
            "shield",
            "Headers, auth flows, dependencies and privacy.",
            90_000,
        ),
        (
            "Analytics",
            "analytics",
            "chart",
            "Privacy-friendly metrics that answer real questions.",
            60_000,
        ),
    ];
    let mut service_ids = Vec::new();
    for (i, (title, slug, icon, summary, price)) in services.iter().enumerate() {
        let id = data::insert(
            "services",
            json!({
                "title": title, "slug": slug, "icon": icon, "summary": summary,
                "body_md": format!("## {title}\n\n{summary}\n\n- Discovery workshop\n- Fixed scope and price\n- Handover with docs"),
                "price_from_cents": price, "position": i, "status": "published",
            }),
        )
        .await?;
        service_ids.push(id);
    }
    let cases = [
        (
            "Northwind relaunch",
            "northwind-relaunch",
            "Northwind",
            0,
            "2026-03-14",
        ),
        (
            "Acme checkout rebuild",
            "acme-checkout",
            "Acme Corp",
            1,
            "2026-06-02",
        ),
        (
            "Globex privacy review",
            "globex-privacy",
            "Globex",
            2,
            "2026-09-20",
        ),
    ];
    for (title, slug, client, service, date) in cases {
        data::insert(
            "cases",
            json!({
                "title": title, "slug": slug, "client": client, "service_id": service_ids[service],
                "summary": format!("How we helped {client} ship faster."),
                "body_md": format!("## The challenge\n\n{client} needed a faster site.\n\n## The result\n\n- 3x faster pages\n- One binary to deploy"),
                "status": "published", "completed_on": date,
            }),
        )
        .await?;
    }
    for (i, (name, role)) in [
        ("Alex Morgan", "Founder, engineering"),
        ("Sam Lee", "Design lead"),
        ("Kim Novak", "Project manager"),
    ]
    .iter()
    .enumerate()
    {
        data::insert("team_members", json!({"name": name, "role": role, "bio": format!("{name} works on {role}."), "position": i})).await?;
    }
    data::insert(
        "pages",
        json!({"title": "About", "slug": "about", "status": "published", "show_in_nav": 1, "position": 1,
               "body_md": "## About us\n\nA small studio that builds **fast** websites.\n\nWe ship single binaries with SQLite inside."}),
    )
    .await?;
    data::insert(
        "pages",
        json!({"title": "Privacy", "slug": "privacy", "status": "published", "show_in_nav": 0, "position": 2,
               "body_md": "## Privacy\n\nThis site sets one session cookie and no trackers. Contact-form messages are stored only to answer you."}),
    )
    .await?;
    data::insert(
        "leads",
        json!({"name": "Jane Doe", "email": "jane@example.com", "company": "Initech", "message": "We would like a quote for a new website.", "status": "new"}),
    )
    .await?;
    Ok(())
}
