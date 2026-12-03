//! CRM preset: companies, contacts and a deals pipeline (drag deals between stages).

use admin::{Action, Column, Field, Filter, Form, Panel, Resource, Row, Table, Widget, choices};
use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::json;

use super::board::{BoardColumn, Card, MoveInput, text};
use super::require_admin;
use crate::data;
use crate::site::render;

pub const STAGES: &[(&str, &str)] = &[
    ("lead", "Lead"),
    ("qualified", "Qualified"),
    ("proposal", "Proposal"),
    ("won", "Won"),
    ("lost", "Lost"),
];
const CONTACT_STATUS: &[(&str, &str)] = &[
    ("lead", "Lead"),
    ("customer", "Customer"),
    ("churned", "Churned"),
];
const INDUSTRIES: &[(&str, &str)] = &[
    ("software", "Software"),
    ("retail", "Retail"),
    ("finance", "Finance"),
    ("health", "Health"),
    ("other", "Other"),
];
const CURRENCIES: &[(&str, &str)] = &[
    ("USD", "USD"),
    ("EUR", "EUR"),
    ("GBP", "GBP"),
    ("RUB", "RUB"),
];

/// Saved by the admin "Companies" resource.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct CompanyInput {
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(url, max_length(255))]
    pub website: Option<String>,
    #[validate(one_of("software", "retail", "finance", "health", "other"))]
    pub industry: Option<String>,
    #[validate(max_length(5000))]
    pub notes: Option<String>,
}

/// Saved by the admin "Contacts" resource.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct ContactInput {
    #[validate(required, max_length(80))]
    pub first_name: String,
    #[validate(max_length(80))]
    pub last_name: Option<String>,
    #[validate(email, max_length(255))]
    pub email: Option<String>,
    #[validate(max_length(40))]
    pub phone: Option<String>,
    pub company_id: Option<String>,
    #[validate(required, one_of("lead", "customer", "churned"))]
    pub status: String,
    pub notes: Option<String>,
}

/// Saved by the admin "Deals" resource. `amount_cents` arrives as text like `1,250.00`.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct DealInput {
    #[validate(required, max_length(200))]
    pub title: String,
    pub company_id: Option<String>,
    pub contact_id: Option<String>,
    #[validate(required, max_length(20))]
    pub amount_cents: String,
    #[validate(required, one_of("USD", "EUR", "GBP", "RUB"))]
    pub currency: String,
    #[validate(required, one_of("lead", "qualified", "proposal", "won", "lost"))]
    pub stage: String,
    pub expected_close: Option<String>,
}

pub fn panel(panel: Panel) -> Panel {
    panel
        .link("Open pipeline", "/app", "kanban")
        .widget(Widget::count("Companies", "companies"))
        .widget(Widget::count("Contacts", "contacts"))
        .widget(Widget::stat("Open deals", || async {
            Ok(db::table("deals")
                .filter(col("stage").is_in(vec!["lead", "qualified", "proposal"]))
                .count()
                .await?
                .to_string())
        }))
        .widget(Widget::stat("Won (USD)", || async {
            let rows: Vec<Row> = db::table("deals")
                .filter(col("stage").eq("won") & col("currency").eq("USD"))
                .get()
                .await?;
            let total: i64 = rows.iter().map(|r| data::int(&r.0, "amount_cents")).sum();
            Ok(ui::money(total, "USD"))
        }))
        .resource(
            Resource::table("companies")
                .label("Company", "Companies")
                .icon("building")
                .group("CRM")
                .sort(1)
                .title("name")
                .input::<CompanyInput>()
                .form(Form::new().fields([
                    Field::text("name").required(),
                    Field::url("website"),
                    Field::select("industry", choices(INDUSTRIES)),
                    Field::textarea("notes").wide(),
                ]))
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::badge("industry"))
                        .column(Column::text("website").searchable())
                        .column(Column::date("created_at").sortable())
                        .filter(Filter::select("industry", choices(INDUSTRIES)))
                        .sort("name", false),
                ),
        )
        .resource(
            Resource::table("contacts")
                .icon("user")
                .group("CRM")
                .sort(2)
                .title("first_name")
                .input::<ContactInput>()
                .form(
                    Form::new().fields([
                        Field::text("first_name").required(),
                        Field::text("last_name"),
                        Field::email("email"),
                        Field::text("phone"),
                        Field::relation("company_id", "companies", "name").label("Company"),
                        Field::select("status", choices(CONTACT_STATUS))
                            .required()
                            .default_value("lead"),
                        Field::textarea("notes").wide(),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(
                            Column::text("first_name")
                                .label("First")
                                .sortable()
                                .searchable(),
                        )
                        .column(
                            Column::text("last_name")
                                .label("Last")
                                .sortable()
                                .searchable(),
                        )
                        .column(Column::text("email").searchable())
                        .column(
                            Column::relation("company_id", "companies", "name").label("Company"),
                        )
                        .column(
                            Column::badge("status")
                                .tones(&[("customer", "success"), ("churned", "danger")]),
                        )
                        .filter(Filter::select("status", choices(CONTACT_STATUS)))
                        .bulk(Action::set(
                            "customer",
                            "Mark customer",
                            "status",
                            "customer",
                        )),
                ),
        )
        .resource(
            Resource::table("deals")
                .icon("dollar")
                .group("CRM")
                .sort(3)
                .input::<DealInput>()
                .form(
                    Form::new().fields([
                        Field::text("title").required().wide(),
                        Field::relation("company_id", "companies", "name").label("Company"),
                        Field::relation("contact_id", "contacts", "first_name").label("Contact"),
                        Field::money("amount_cents").label("Amount").required(),
                        Field::select("currency", choices(CURRENCIES))
                            .required()
                            .default_value("USD"),
                        Field::select("stage", choices(STAGES))
                            .required()
                            .default_value("lead"),
                        Field::date("expected_close"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("title").sortable().searchable())
                        .column(
                            Column::relation("company_id", "companies", "name").label("Company"),
                        )
                        .column(Column::money("amount_cents").label("Amount").sortable())
                        .column(Column::badge("stage").tones(&[
                            ("won", "success"),
                            ("lost", "danger"),
                            ("proposal", "info"),
                        ]))
                        .column(Column::date("expected_close").sortable())
                        .filter(Filter::select("stage", choices(STAGES)))
                        .bulk(Action::set("won", "Mark won", "stage", "won"))
                        .bulk(Action::set("lost", "Mark lost", "stage", "lost"))
                        .row_action(Action::set("won", "Mark won", "stage", "won")),
                ),
        )
}

pub fn routes(route: &mut Router) {
    route.get("/", home);
    route
        .prefix("/app")
        .middleware(require_admin())
        .group(|route| {
            route.get("/", pipeline);
            route.post("/deals/move", move_deal);
        });
}

pub async fn home(session: Session) -> laravel::Result<View> {
    Ok(render(
        &session,
        "site::app.landing",
        "/",
        json!({
            "features": [
                {"icon": "building", "title": "Companies and contacts", "text": "Search, filter and bulk-update your accounts."},
                {"icon": "dollar", "title": "Deals pipeline", "text": "Drag deals between stages; totals update in the admin."},
                {"icon": "database", "title": "Your data", "text": "One SQLite file you can back up with cp."},
            ],
            "cta": {"label": "Open pipeline", "url": "/app"},
        }),
    ))
}

pub async fn pipeline(session: Session) -> laravel::Result<View> {
    let deals: Vec<Row> = db::table("deals")
        .order_by(col("position").asc())
        .get()
        .await?;
    let companies: Vec<Row> = db::table("companies").get().await?;
    let company = |id: &str| {
        companies
            .iter()
            .find(|c| data::text(&c.0, "id") == id)
            .map(|c| text(&c.0, "name"))
            .unwrap_or_default()
    };
    let columns: Vec<BoardColumn> = STAGES
        .iter()
        .map(|(stage, name)| BoardColumn {
            id: (*stage).into(),
            name: (*name).into(),
            cards: deals
                .iter()
                .filter(|d| data::text(&d.0, "stage") == *stage)
                .map(|d| Card {
                    id: text(&d.0, "id"),
                    title: text(&d.0, "title"),
                    meta: company(data::text(&d.0, "company_id")),
                    badge: ui::money(
                        data::int(&d.0, "amount_cents"),
                        data::text(&d.0, "currency"),
                    ),
                    tone: "outline".into(),
                    url: format!("/admin/r/deals/{}/edit", text(&d.0, "id")),
                })
                .collect(),
        })
        .collect();
    Ok(render(
        &session,
        "site::app.board",
        "/app",
        json!({"board": {"name": "Deals pipeline", "description": "Drag a deal to change its stage."}, "columns": columns, "move_url": "/app/deals/move", "add_url": ""}),
    ))
}

pub async fn move_deal(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let input: MoveInput = request.validate().await?;
    if !STAGES.iter().any(|(s, _)| *s == input.column) {
        return Err(laravel::abort_with(422, "Unknown stage."));
    }
    data::find_by("deals", "id", &input.task)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "No such deal."))?;
    data::move_to(
        "deals",
        &input.task,
        "stage",
        &input.column,
        input.position as usize,
    )
    .await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn seed() -> laravel::Result<()> {
    if data::has_rows("companies").await? {
        return Ok(());
    }
    let companies = [
        ("Acme Corp", "https://acme.example", "software"),
        ("Globex", "https://globex.example", "finance"),
        ("Initech", "", "retail"),
    ];
    let mut ids = Vec::new();
    for (name, website, industry) in companies {
        ids.push(
            data::insert(
                "companies",
                json!({"name": name, "website": website, "industry": industry}),
            )
            .await?,
        );
    }
    let contacts = [
        ("Ada", "Lovelace", "ada@acme.example", 0, "customer"),
        ("Grace", "Hopper", "grace@globex.example", 1, "lead"),
        ("Linus", "T", "linus@initech.example", 2, "lead"),
    ];
    let mut contact_ids = Vec::new();
    for (first, last, email, company, status) in contacts {
        contact_ids.push(
            data::insert("contacts", json!({"first_name": first, "last_name": last, "email": email, "company_id": ids[company], "status": status})).await?,
        );
    }
    let deals = [
        ("Website redesign", 0, 1_200_000, "proposal"),
        ("Annual support", 0, 480_000, "won"),
        ("Data migration", 1, 2_500_000, "qualified"),
        ("POS integration", 2, 900_000, "lead"),
        ("Mobile app", 1, 3_000_000, "lead"),
    ];
    for (i, (title, company, amount, stage)) in deals.iter().enumerate() {
        data::insert(
            "deals",
            json!({"title": title, "company_id": ids[*company], "contact_id": contact_ids[*company], "amount_cents": amount, "currency": "USD", "stage": stage, "position": i, "expected_close": "2027-01-31"}),
        )
        .await?;
    }
    Ok(())
}
