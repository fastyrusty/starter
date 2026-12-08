//! Route guard: the route table itself is checked, so a new route without protection fails CI
//! even if nobody remembered to write a test for it (ADR "compiler ≠ logic review").
//!
//! For every compiled preset:
//! - every `/admin…` and `/app…` route (except the login form) has `RequireAdmin`, and a guest
//!   gets a redirect to `/admin/login` (or 401 when asking for JSON);
//! - every route that changes state has CSRF protection, and a cross-site request without a
//!   token gets 403 with `X-CSRF-Error: token-mismatch` even from a signed-in admin;
//! - every public POST route is throttled.

use laravel::routing::RouteInfo;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::json;

/// Routes a guest may call under `/admin`.
const GUEST_ALLOWED: &[(&str, &str)] = &[("GET", "/admin/login"), ("POST", "/admin/login")];

/// Framework routes that authenticate by other means (Laravel Rust's signed workflow URLs).
const FRAMEWORK: &[&str] = &["/_workflow/resume"];

const WRITES: &[&str] = &["POST", "PUT", "PATCH", "DELETE"];

fn is_private(uri: &str) -> bool {
    ["/admin", "/app"]
        .iter()
        .any(|p| uri == *p || uri.starts_with(&format!("{p}/")))
}

/// `/admin/r/{slug}/{id}` → `/admin/r/x/x`: the guard must answer before the handler looks.
fn fill(uri: &str) -> String {
    let mut out = String::new();
    let mut in_param = false;
    for c in uri.chars() {
        match c {
            '{' => in_param = true,
            '}' => {
                in_param = false;
                out.push('x');
            }
            _ if !in_param => out.push(c),
            _ => {}
        }
    }
    out
}

fn methods(route: &RouteInfo) -> impl Iterator<Item = &str> {
    route
        .methods
        .iter()
        .map(String::as_str)
        .filter(|m| *m != "HEAD")
}

fn send(app: &Application, method: &str, uri: &str) -> TestRequest {
    match method {
        "GET" => app.get(uri),
        "POST" => app.post(uri),
        "PUT" => app.put(uri),
        "PATCH" => app.patch(uri),
        "DELETE" => app.delete(uri),
        other => panic!("route guard does not know the method {other}"),
    }
}

fn has(route: &RouteInfo, middleware: &str) -> bool {
    route.middleware.iter().any(|m| m.ends_with(middleware))
}

fn checked_routes(app: &Application) -> Vec<&RouteInfo> {
    let routes: Vec<&RouteInfo> = app
        .routes()
        .iter()
        .filter(|r| !FRAMEWORK.contains(&r.uri.as_str()))
        .collect();
    assert!(routes.len() > 10, "the route table looks empty");
    routes
}

/// The route table: private routes have `RequireAdmin`, writes have CSRF, public writes a throttle.
fn assert_route_table(app: &Application) {
    let mut problems = Vec::new();
    for route in checked_routes(app) {
        for method in methods(route) {
            let name = format!("{method} {} ({})", route.uri, route.handler);
            let guest_ok = GUEST_ALLOWED.contains(&(method, route.uri.as_str()));
            if is_private(&route.uri) && !guest_ok && !has(route, "::RequireAdmin") {
                problems.push(format!("{name}: no RequireAdmin"));
            }
            if WRITES.contains(&method) && !has(route, "::PreventRequestForgery") {
                problems.push(format!("{name}: no CSRF protection"));
            }
            if WRITES.contains(&method)
                && (!is_private(&route.uri) || guest_ok)
                && !has(route, "::Throttle")
            {
                problems.push(format!("{name}: public write without Throttle"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "unprotected routes:\n{}",
        problems.join("\n")
    );
}

/// Guests are sent to the login page (HTML) or get 401 (JSON) on every private route.
async fn assert_guests_are_turned_away(app: &Application) {
    for route in checked_routes(app) {
        for method in methods(route) {
            if !is_private(&route.uri) || GUEST_ALLOWED.contains(&(method, route.uri.as_str())) {
                continue;
            }
            let uri = fill(&route.uri);
            let page = send(app, method, &uri).await;
            assert_eq!(page.status(), 302, "{method} {uri} as a guest");
            let location = page.header("location").unwrap_or_default();
            assert!(
                location.starts_with("/admin/login"),
                "{method} {uri} as a guest redirects to {location}"
            );
            send(app, method, &uri)
                .header("accept", "application/json")
                .await
                .assert_status(401);
        }
    }
}

/// A cross-site write without a CSRF token is refused, even with an admin session.
async fn assert_writes_need_csrf(app: &Application) {
    let id = admin::auth::upsert_local_user("admin@example.com", "Admin", "password", "admin")
        .await
        .unwrap();
    for route in checked_routes(app) {
        for method in methods(route).filter(|m| WRITES.contains(m)) {
            let uri = fill(&route.uri);
            let response = send(app, method, &uri)
                .header("sec-fetch-site", "cross-site")
                .with_session(json!({ "admin.id": id }))
                .await;
            assert_eq!(
                response.status(),
                403,
                "{method} {uri} cross-site without a token"
            );
            assert_eq!(
                response.header("x-csrf-error"),
                Some("token-mismatch"),
                "{method} {uri} cross-site without a token carries X-CSRF-Error"
            );
        }
    }
}

/// One module per preset (each is its own application), compiled only with its feature.
macro_rules! guard_tests {
    ($($feature:literal => $preset:ident),* $(,)?) => {$(
        #[cfg(feature = $feature)]
        mod $preset {
            use super::*;

            fn make() -> Application {
                app::testing::preset($feature).create()
            }

            #[laravel::test(app = make)]
            async fn route_table_is_protected(app: Application) {
                assert_route_table(&app);
            }

            #[laravel::test(app = make)]
            async fn guests_are_turned_away(app: Application) {
                assert_guests_are_turned_away(&app).await;
            }

            #[laravel::test(app = make)]
            async fn writes_need_csrf(app: Application) {
                assert_writes_need_csrf(&app).await;
            }
        }
    )*};
}

guard_tests!(
    "crm" => crm,
    "kanban" => kanban,
    "blog" => blog,
    "corporate" => corporate,
    "shop" => shop,
);
