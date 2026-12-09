//! Route guard: the route table itself is checked, so a new route without protection fails CI
//! even if nobody remembered to write a test for it (ADR "compiler ≠ logic review").
//!
//! For every compiled preset:
//! - every `/admin…` and `/app…` route (except the login form) has `RequireAdmin`, and a guest
//!   gets a redirect to `/admin/login` (or 401 when asking for JSON);
//! - every route that changes state has CSRF protection, and a cross-site request without a
//!   token gets 403 with `X-CSRF-Error: token-mismatch` even from a signed-in admin;
//! - every public POST route is throttled;
//! - the managed contract API (`/api/v1…`, `/mcp`) is the exception to the CSRF rule: it has no
//!   cookie session and no CSRF check, by design (a Bearer token in `Authorization` is the
//!   credential, and a browser never sends it cross-site), so a write without the token gets
//!   401. Checked with the add-on mounted by `ManagedServiceProvider::for_tests`.

use laravel::routing::RouteInfo;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::json;

/// Routes a guest may call under `/admin`.
const GUEST_ALLOWED: &[(&str, &str)] = &[("GET", "/admin/login"), ("POST", "/admin/login")];

/// Framework routes that authenticate by other means (Laravel Rust's signed workflow URLs).
const FRAMEWORK: &[&str] = &["/_workflow/resume"];

/// The managed contract API: Bearer tokens, no session, no CSRF (see the module docs).
const TOKEN_API: &[&str] = &["/api/v1", "/mcp"];

/// Token-API writes that answer without a token: the MCP transport's DELETE (session end) is
/// not offered and answers 405 to everyone. (Reads may be public: published entries, the
/// manifest; `tests/managed.rs` covers which.)
const TOKEN_API_OPEN_WRITES: &[(&str, &str)] = &[("DELETE", "/mcp")];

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

fn is_token_api(uri: &str) -> bool {
    TOKEN_API
        .iter()
        .any(|p| uri == *p || uri.starts_with(&format!("{p}/")))
}

fn has(route: &RouteInfo, middleware: &str) -> bool {
    route.middleware.iter().any(|m| m.ends_with(middleware))
}

fn checked_routes(app: &Application) -> Vec<&RouteInfo> {
    let routes: Vec<&RouteInfo> = app
        .routes()
        .iter()
        .filter(|r| !FRAMEWORK.contains(&r.uri.as_str()) && !is_token_api(&r.uri))
        .collect();
    // A headless blog has few routes (public pages, /media, /healthz).
    assert!(routes.len() > 5, "the route table looks empty");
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

/// The token API: no session or CSRF middleware on any route, and no write without a token.
async fn assert_token_api_needs_a_token(app: &Application) {
    let routes: Vec<&RouteInfo> = app
        .routes()
        .iter()
        .filter(|r| is_token_api(&r.uri))
        .collect();
    assert!(
        routes.iter().any(|r| r.uri.starts_with("/api/v1/")),
        "the managed API is not mounted"
    );
    for route in routes {
        for method in methods(route) {
            let name = format!("{method} {} ({})", route.uri, route.handler);
            for session in ["::StartSession", "::PreventRequestForgery"] {
                assert!(!has(route, session), "{name}: {session} on a token route");
            }
            if !WRITES.contains(&method)
                || TOKEN_API_OPEN_WRITES.contains(&(method, route.uri.as_str()))
            {
                continue;
            }
            let uri = fill(&route.uri);
            let response = send(app, method, &uri)
                .header("accept", "application/json")
                .header("content-type", "application/json")
                .await;
            assert_eq!(response.status(), 401, "{name} without a token");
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

            fn make_managed() -> Application {
                app::testing::preset($feature)
                    .with_providers(|providers| {
                        providers.add(managed::ManagedServiceProvider::for_tests(
                            app::managed_site,
                        ));
                    })
                    .create()
            }

            #[laravel::test(app = make_managed)]
            async fn managed_route_table_is_protected(app: Application) {
                assert_route_table(&app);
                assert_token_api_needs_a_token(&app).await;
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
