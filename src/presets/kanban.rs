//! Kanban preset: boards, columns and tasks with drag-and-drop (vanilla JS in `ui.js`).

use admin::{Column, Field, Filter, Form, Panel, Resource, Row, Table, Widget, choices};
use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::json;

use super::board::{BoardColumn, Card, MoveInput, text};
use super::require_admin;
use crate::data;
use crate::site::render;

const PRIORITY: &[(&str, &str)] = &[
    ("low", "Low"),
    ("normal", "Normal"),
    ("high", "High"),
    ("urgent", "Urgent"),
];

/// Saved by the admin "Tasks" resource.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct TaskInput {
    #[validate(required, max_length(26))]
    pub board_id: String,
    #[validate(required, max_length(26))]
    pub column_id: String,
    #[validate(required, max_length(200))]
    pub title: String,
    pub description: Option<String>,
    #[validate(required, one_of("low", "normal", "high", "urgent"))]
    pub priority: String,
    #[validate(max_length(120))]
    pub assignee: Option<String>,
    pub due_date: Option<String>,
    pub position: Option<String>,
}

/// The "add a card" form at the bottom of a board column.
#[laravel::input]
#[validate(anyone)]
pub struct QuickTask {
    #[validate(required, max_length(26))]
    pub column_id: String,
    #[validate(required, max_length(200))]
    pub title: String,
}

pub fn panel(panel: Panel) -> Panel {
    panel
        .link("Open boards", "/app", "kanban")
        .widget(Widget::count("Boards", "boards"))
        .widget(Widget::count("Tasks", "tasks"))
        .widget(Widget::stat("Urgent", || async {
            Ok(db::table("tasks")
                .filter(col("priority").eq("urgent"))
                .count()
                .await?
                .to_string())
        }))
        .resource(
            Resource::table("boards")
                .icon("kanban")
                .group("Work")
                .sort(1)
                .title("name")
                .public_url("/app/boards/{slug}")
                .form(Form::new().fields([
                    Field::text("name").required(),
                    Field::slug("slug", "name"),
                    Field::textarea("description").wide(),
                ]))
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::text("slug"))
                        .column(Column::date("created_at").sortable()),
                ),
        )
        .resource(
            Resource::table("board_columns")
                .label("Column", "Columns")
                .icon("layers")
                .group("Work")
                .sort(2)
                .title("name")
                .form(
                    Form::new().fields([
                        Field::relation("board_id", "boards", "name")
                            .label("Board")
                            .required(),
                        Field::text("name").required(),
                        Field::number("position").default_value(0),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::relation("board_id", "boards", "name").label("Board"))
                        .column(Column::number("position").sortable())
                        .sort("position", false),
                ),
        )
        .resource(
            Resource::table("tasks")
                .icon("check")
                .group("Work")
                .sort(3)
                .input::<TaskInput>()
                .form(
                    Form::new().fields([
                        Field::text("title").required().wide(),
                        Field::relation("board_id", "boards", "name")
                            .label("Board")
                            .required(),
                        Field::relation("column_id", "board_columns", "name")
                            .label("Column")
                            .required(),
                        Field::markdown("description").wide(),
                        Field::select("priority", choices(PRIORITY))
                            .required()
                            .default_value("normal"),
                        Field::text("assignee"),
                        Field::date("due_date"),
                        Field::number("position").default_value(0),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("title").sortable().searchable())
                        .column(
                            Column::relation("column_id", "board_columns", "name").label("Column"),
                        )
                        .column(Column::badge("priority").tones(&[
                            ("high", "warning"),
                            ("urgent", "danger"),
                            ("low", "outline"),
                        ]))
                        .column(Column::text("assignee").searchable())
                        .column(Column::date("due_date").sortable())
                        .filter(Filter::select("priority", choices(PRIORITY)))
                        .bulk(admin::Action::set(
                            "urgent",
                            "Mark urgent",
                            "priority",
                            "urgent",
                        )),
                ),
        )
}

pub fn routes(route: &mut Router) {
    route.get("/", home);
    route
        .prefix("/app")
        .middleware(require_admin())
        .group(|route| {
            route.get("/", boards);
            route.get("/boards/{slug}", board);
            route.post("/boards/{slug}/tasks", quick_add);
            route.post("/tasks/move", move_task);
        });
}

pub async fn home(session: Session) -> laravel::Result<View> {
    Ok(render(
        &session,
        "site::app.landing",
        "/",
        json!({
            "features": [
                {"icon": "kanban", "title": "Boards", "text": "One board per project, columns you name yourself."},
                {"icon": "check", "title": "Drag and drop", "text": "Move cards between columns; order is saved instantly."},
                {"icon": "shield", "title": "Private", "text": "Boards live behind the admin login, data stays in SQLite."},
            ],
            "cta": {"label": "Open boards", "url": "/app"},
        }),
    ))
}

pub async fn boards(session: Session) -> laravel::Result<View> {
    let rows: Vec<Row> = db::table("boards")
        .order_by(col("name").asc())
        .get()
        .await?;
    let mut boards = Vec::new();
    for row in rows {
        let mut board = row.0;
        let count = db::table("tasks")
            .filter(col("board_id").eq(text(&board, "id")))
            .count()
            .await?;
        board.insert("tasks".into(), count.into());
        boards.push(board);
    }
    Ok(render(
        &session,
        "site::app.boards",
        "/app",
        json!({"boards": boards}),
    ))
}

pub async fn board(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let board = data::find_by("boards", "slug", &slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let board_id = text(&board, "id");
    let column_rows: Vec<Row> = db::table("board_columns")
        .filter(col("board_id").eq(board_id.clone()))
        .order_by(col("position").asc())
        .get()
        .await?;
    let task_rows: Vec<Row> = db::table("tasks")
        .filter(col("board_id").eq(board_id))
        .order_by(col("position").asc())
        .get()
        .await?;
    let columns: Vec<BoardColumn> = column_rows
        .into_iter()
        .map(|c| {
            let id = text(&c.0, "id");
            let cards = task_rows
                .iter()
                .filter(|t| text(&t.0, "column_id") == id)
                .map(|t| {
                    let priority = text(&t.0, "priority");
                    Card {
                        id: text(&t.0, "id"),
                        title: text(&t.0, "title"),
                        meta: [text(&t.0, "assignee"), text(&t.0, "due_date")]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                        tone: match priority.as_str() {
                            "urgent" => "danger",
                            "high" => "warning",
                            _ => "outline",
                        }
                        .into(),
                        badge: priority,
                        url: format!("/admin/r/tasks/{}/edit", text(&t.0, "id")),
                    }
                })
                .collect();
            BoardColumn {
                id,
                name: text(&c.0, "name"),
                cards,
            }
        })
        .collect();
    Ok(render(
        &session,
        "site::app.board",
        "/app",
        json!({"board": board, "columns": columns, "move_url": "/app/tasks/move", "add_url": format!("/app/boards/{slug}/tasks")}),
    ))
}

pub async fn quick_add(
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    let board = data::find_by("boards", "slug", &slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let input: QuickTask = request.validate().await?;
    let column = data::find_by("board_columns", "id", &input.column_id)
        .await?
        .filter(|c| data::text(c, "board_id") == data::text(&board, "id"))
        .ok_or_else(|| laravel::abort_with(422, "That column is not on this board."))?;
    let position = db::table("tasks")
        .filter(col("column_id").eq(input.column_id.clone()))
        .count()
        .await?;
    data::insert(
        "tasks",
        json!({"board_id": data::text(&board, "id"), "column_id": data::text(&column, "id"), "title": input.title.trim(), "priority": "normal", "position": position}),
    )
    .await?;
    Ok(Redirect::to(format!("/app/boards/{slug}")).with("status", "Card added."))
}

pub async fn move_task(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let input: MoveInput = request.validate().await?;
    let task = data::find_by("tasks", "id", &input.task)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "No such task."))?;
    let column = data::find_by("board_columns", "id", &input.column)
        .await?
        .filter(|c| data::text(c, "board_id") == data::text(&task, "board_id"))
        .ok_or_else(|| laravel::abort_with(422, "That column is not on the task's board."))?;
    data::move_to(
        "tasks",
        &input.task,
        "column_id",
        data::text(&column, "id"),
        input.position as usize,
    )
    .await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn seed() -> laravel::Result<()> {
    if data::has_rows("boards").await? {
        return Ok(());
    }
    let board = data::insert("boards", json!({"name": "Product launch", "slug": "product-launch", "description": "Everything for the v1 launch."})).await?;
    let mut columns = Vec::new();
    for (i, name) in ["Backlog", "In progress", "Review", "Done"]
        .iter()
        .enumerate()
    {
        columns.push(
            data::insert(
                "board_columns",
                json!({"board_id": board, "name": name, "position": i}),
            )
            .await?,
        );
    }
    let tasks = [
        ("Write landing copy", 0, "normal", "Sam"),
        ("Pick a domain", 0, "low", ""),
        ("Set up Caddy and TLS", 1, "high", "Alex"),
        ("SQLite backups", 1, "urgent", "Alex"),
        ("Review admin roles", 2, "normal", "Kim"),
        ("Create repository", 3, "normal", "Alex"),
    ];
    for (i, (title, column, priority, assignee)) in tasks.iter().enumerate() {
        data::insert(
            "tasks",
            json!({"board_id": board, "column_id": columns[*column], "title": title, "priority": priority, "assignee": assignee, "position": i}),
        )
        .await?;
    }
    let personal = data::insert(
        "boards",
        json!({"name": "Personal", "slug": "personal", "description": "Small things."}),
    )
    .await?;
    for (i, name) in ["To do", "Done"].iter().enumerate() {
        data::insert(
            "board_columns",
            json!({"board_id": personal, "name": name, "position": i}),
        )
        .await?;
    }
    Ok(())
}
