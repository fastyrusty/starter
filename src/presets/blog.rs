//! Blog preset: posts, categories, tags and moderated comments.

use admin::Row;
#[cfg(not(feature = "headless"))]
use admin::{Action, Column, Field, Filter, Form, Panel, Resource, Table, Widget, choices};
use laravel::db::{self, col};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::{Value, json};

use crate::data::{self, objects};
use crate::site::render;

#[cfg(not(feature = "headless"))]
const POST_STATUS: &[(&str, &str)] = &[
    ("draft", "Draft"),
    ("published", "Published"),
    ("archived", "Archived"),
];
#[cfg(not(feature = "headless"))]
const COMMENT_STATUS: &[(&str, &str)] = &[
    ("pending", "Pending"),
    ("approved", "Approved"),
    ("spam", "Spam"),
];
const PER_PAGE: u64 = 10;

// ------------------------------------------------------------------ typed inputs

/// Saved by the admin "Posts" resource.
#[cfg(not(feature = "headless"))]
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct PostInput {
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(200))]
    pub slug: Option<String>,
    #[validate(max_length(500))]
    pub excerpt: Option<String>,
    pub body_md: Option<String>,
    pub cover_image: Option<String>,
    pub category_id: Option<String>,
    #[serde(default)]
    pub tag_ids: Vec<String>,
    #[validate(max_length(120))]
    pub author: Option<String>,
    #[validate(required, one_of("draft", "published", "archived"))]
    pub status: String,
    #[serde(default)]
    pub featured: bool,
    pub published_at: Option<String>,
}

/// The public comment form.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize)]
pub struct CommentInput {
    #[validate(required, max_length(80))]
    pub author_name: String,
    #[validate(email, max_length(255))]
    pub author_email: Option<String>,
    #[validate(required, min_length(2), max_length(2000))]
    pub body: String,
}

// ------------------------------------------------------------------ admin

/// The admin resources of this preset (not in a `headless` build).
#[cfg(not(feature = "headless"))]
pub fn panel(panel: Panel) -> Panel {
    panel
        .widget(Widget::count("Posts", "posts"))
        .widget(Widget::stat("Pending comments", || async {
            Ok(db::table("comments")
                .filter(col("status").eq("pending"))
                .count()
                .await?
                .to_string())
        }))
        .widget(Widget::count("Categories", "categories"))
        .widget(Widget::count("Tags", "tags"))
        .resource(
            Resource::table("posts")
                .icon("file")
                .group("Blog")
                .sort(1)
                .public_url("/posts/{slug}")
                .input::<PostInput>()
                .form(
                    Form::new().fields([
                        Field::text("title").required().max_length(200).wide(),
                        Field::slug("slug", "title"),
                        Field::text("author"),
                        Field::textarea("excerpt").max_length(500).wide(),
                        Field::markdown("body_md").label("Body").wide(),
                        Field::image("cover_image"),
                        Field::relation("category_id", "categories", "name").label("Category"),
                        Field::relation_many("tag_ids", "tags", "name").label("Tags"),
                        Field::select("status", choices(POST_STATUS))
                            .required()
                            .default_value("draft"),
                        Field::datetime("published_at"),
                        Field::boolean("featured"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::image("cover_image").label(""))
                        .column(Column::text("title").sortable().searchable())
                        .column(
                            Column::relation("category_id", "categories", "name").label("Category"),
                        )
                        .column(
                            Column::badge("status")
                                .tones(&[("published", "success"), ("archived", "warning")]),
                        )
                        .column(Column::boolean("featured"))
                        .column(Column::date("published_at").sortable())
                        .filter(Filter::select("status", choices(POST_STATUS)))
                        .filter(Filter::boolean("featured"))
                        .bulk(Action::set("publish", "Publish", "status", "published"))
                        .bulk(Action::set("archive", "Archive", "status", "archived"))
                        .sort("published_at", true),
                ),
        )
        .resource(
            Resource::table("categories")
                .label("Category", "Categories")
                .icon("folder")
                .group("Blog")
                .sort(2)
                .title("name")
                .public_url("/categories/{slug}")
                .form(Form::new().fields([
                    Field::text("name").required(),
                    Field::slug("slug", "name"),
                    Field::textarea("description").wide(),
                ]))
                .columns(
                    Table::new()
                        .column(Column::text("name").sortable().searchable())
                        .column(Column::text("slug"))
                        .sort("name", false),
                ),
        )
        .resource(
            Resource::table("tags")
                .icon("tag")
                .group("Blog")
                .sort(3)
                .title("name")
                .public_url("/tags/{slug}")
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
            Resource::table("comments")
                .icon("message")
                .group("Blog")
                .sort(4)
                .title("author_name")
                .form(
                    Form::new().fields([
                        Field::relation("post_id", "posts", "title")
                            .label("Post")
                            .required(),
                        Field::text("author_name").required(),
                        Field::email("author_email"),
                        Field::textarea("body").required().wide(),
                        Field::select("status", choices(COMMENT_STATUS))
                            .required()
                            .default_value("pending"),
                    ]),
                )
                .columns(
                    Table::new()
                        .column(Column::text("author_name").label("Author").searchable())
                        .column(Column::text("body").searchable())
                        .column(Column::relation("post_id", "posts", "title").label("Post"))
                        .column(Column::badge("status").tones(&[
                            ("approved", "success"),
                            ("pending", "warning"),
                            ("spam", "danger"),
                        ]))
                        .column(Column::date("created_at").sortable())
                        .filter(Filter::select("status", choices(COMMENT_STATUS)))
                        .bulk(Action::set("approve", "Approve", "status", "approved"))
                        .bulk(Action::set("spam", "Mark as spam", "status", "spam"))
                        .row_action(Action::set("approve", "Approve", "status", "approved")),
                ),
        )
}

// ------------------------------------------------------------------ public

pub fn routes(route: &mut Router) {
    route.get("/", index);
    route.get("/posts/{slug}", show);
    route
        .post("/posts/{slug}/comments", comment)
        .middleware(Throttle::per_minute(5).bucket("comments"));
    route.get("/categories", categories);
    route.get("/categories/{slug}", category);
    route.get("/tags/{slug}", tag);
}

fn page_number(request: &Request) -> u64 {
    admin::support::query_pairs(request)
        .into_iter()
        .find(|(k, _)| k == "page")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(1u64)
        .max(1)
}

/// Published posts, newest first, with their category; `filter` narrows the list.
async fn posts(filter: Option<db::Condition>, page: u64) -> laravel::Result<(Vec<Value>, u64)> {
    let mut query = db::table("posts").filter(col("status").eq("published"));
    if let Some(filter) = filter {
        query = query.filter(filter);
    }
    let total = query.count().await?;
    let rows: Vec<Row> = query
        .order_by(col("published_at").desc())
        .limit(PER_PAGE)
        .offset((page - 1) * PER_PAGE)
        .get()
        .await?;
    let categories = category_names().await?;
    let posts = rows
        .into_iter()
        .map(|row| {
            let mut post = row.0;
            let category = post
                .get("category_id")
                .and_then(Value::as_str)
                .and_then(|id| categories.get(id))
                .cloned();
            post.insert("category".into(), category.unwrap_or(Value::Null));
            Value::Object(post)
        })
        .collect();
    Ok((posts, total.div_ceil(PER_PAGE).max(1)))
}

async fn category_names() -> laravel::Result<std::collections::HashMap<String, Value>> {
    let rows: Vec<Row> = db::table("categories").get().await?;
    Ok(rows
        .into_iter()
        .map(|r| (data::text(&r.0, "id").to_owned(), Value::Object(r.0)))
        .collect())
}

pub async fn index(request: Request) -> laravel::Result<View> {
    let page = page_number(&request);
    let (posts, pages) = posts(None, page).await?;
    let session = request.session()?;
    Ok(render(
        session,
        "site::blog.index",
        "/",
        json!({"posts": posts, "page": page, "pages": pages, "heading": Value::Null}),
    ))
}

pub async fn show(Params(slug): Params<String>, session: Session) -> laravel::Result<View> {
    let post = data::find_by("posts", "slug", &slug)
        .await?
        .filter(|p| data::text(p, "status") == "published")
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let comments: Vec<Row> = db::table("comments")
        .filter(
            col("post_id").eq(data::text(&post, "id").to_owned()) & col("status").eq("approved"),
        )
        .order_by(col("created_at").asc())
        .get()
        .await?;
    let tag_ids = admin::values::ids_of(post.get("tag_ids"));
    let tags: Vec<Row> = if tag_ids.is_empty() {
        Vec::new()
    } else {
        db::table("tags")
            .filter(col("id").is_in(tag_ids))
            .order_by(col("name").asc())
            .get()
            .await?
    };
    let category = match post.get("category_id").and_then(Value::as_str) {
        Some(id) => data::find_by("categories", "id", id).await?,
        None => None,
    };
    Ok(render(
        &session,
        "site::blog.show",
        "/",
        json!({"post": post, "comments": objects(comments), "tags": objects(tags), "category": category}),
    ))
}

pub async fn comment(Params(slug): Params<String>, request: Request) -> laravel::Result<Redirect> {
    let post = data::find_by("posts", "slug", &slug)
        .await?
        .filter(|p| data::text(p, "status") == "published")
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let input: CommentInput = request.validate().await?;
    data::insert(
        "comments",
        json!({
            "post_id": data::text(&post, "id"),
            "author_name": input.author_name.trim(),
            "author_email": input.author_email,
            "body": input.body.trim(),
            "status": "pending",
        }),
    )
    .await?;
    Ok(Redirect::to(format!("/posts/{slug}#comments")).with(
        "status",
        "Thanks! Your comment will appear after moderation.",
    ))
}

pub async fn categories(session: Session) -> laravel::Result<View> {
    let rows: Vec<Row> = db::table("categories")
        .order_by(col("name").asc())
        .get()
        .await?;
    let tags: Vec<Row> = db::table("tags").order_by(col("name").asc()).get().await?;
    Ok(render(
        &session,
        "site::blog.categories",
        "/categories",
        json!({"categories": objects(rows), "tags": objects(tags)}),
    ))
}

pub async fn category(Params(slug): Params<String>, request: Request) -> laravel::Result<View> {
    let category = data::find_by("categories", "slug", &slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let page = page_number(&request);
    let (posts, pages) = posts(
        Some(col("category_id").eq(data::text(&category, "id").to_owned())),
        page,
    )
    .await?;
    let heading = format!("Category: {}", data::text(&category, "name"));
    Ok(render(
        request.session()?,
        "site::blog.index",
        "/categories",
        json!({"posts": posts, "page": page, "pages": pages, "heading": heading}),
    ))
}

pub async fn tag(Params(slug): Params<String>, request: Request) -> laravel::Result<View> {
    let tag = data::find_by("tags", "slug", &slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let page = page_number(&request);
    let needle = format!("\"{}\"", data::text(&tag, "id"));
    let (posts, pages) = posts(Some(col("tag_ids").contains(needle.as_str())), page).await?;
    let heading = format!("Tag: {}", data::text(&tag, "name"));
    Ok(render(
        request.session()?,
        "site::blog.index",
        "/categories",
        json!({"posts": posts, "page": page, "pages": pages, "heading": heading}),
    ))
}

// ------------------------------------------------------------------ seed

pub async fn seed() -> laravel::Result<()> {
    if data::has_rows("posts").await? {
        return Ok(());
    }
    let mut categories = Vec::new();
    for (name, slug) in [
        ("Engineering", "engineering"),
        ("Design", "design"),
        ("Notes", "notes"),
    ] {
        categories.push(
            data::insert(
                "categories",
                json!({"name": name, "slug": slug, "description": format!("Posts about {name}.")}),
            )
            .await?,
        );
    }
    let mut tags = Vec::new();
    for (name, slug) in [
        ("Rust", "rust"),
        ("SQLite", "sqlite"),
        ("CSS", "css"),
        ("Deploy", "deploy"),
    ] {
        tags.push(data::insert("tags", json!({"name": name, "slug": slug})).await?);
    }
    let posts = [
        (
            "One binary, zero drama",
            "one-binary",
            0,
            vec![0, 3],
            "2026-11-02T09:00:00Z",
            true,
        ),
        (
            "SQLite is enough",
            "sqlite-is-enough",
            0,
            vec![1],
            "2026-11-12T09:00:00Z",
            false,
        ),
        (
            "An 8px spacing system",
            "8px-spacing",
            1,
            vec![2],
            "2026-11-20T09:00:00Z",
            false,
        ),
        (
            "Shipping notes",
            "shipping-notes",
            2,
            vec![3],
            "2026-11-28T09:00:00Z",
            false,
        ),
    ];
    let mut first = String::new();
    for (title, slug, category, post_tags, date, featured) in posts {
        let tag_ids: Vec<&String> = post_tags.iter().map(|i| &tags[*i]).collect();
        let id = data::insert(
            "posts",
            json!({
                "title": title, "slug": slug, "author": "Admin",
                "excerpt": format!("{title}: a short read."),
                "body_md": format!("## {title}\n\nThis post is demo content. Edit it in **/admin**.\n\n```rust\nfn main() {{ println!(\"hello\"); }}\n```\n\n- Fast\n- Simple"),
                "category_id": categories[category], "tag_ids": serde_json::to_string(&tag_ids).unwrap_or_default(),
                "status": "published", "featured": i64::from(featured), "published_at": date,
            }),
        )
        .await?;
        if first.is_empty() {
            first = id;
        }
    }
    data::insert("comments", json!({"post_id": first, "author_name": "Riley", "body": "Great write-up, thanks!", "status": "approved"})).await?;
    data::insert("comments", json!({"post_id": first, "author_name": "Spammy", "body": "Buy now!!!", "status": "pending"})).await?;
    Ok(())
}
