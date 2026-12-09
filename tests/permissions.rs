//! Permission matrix: role × action → allowed, checked over HTTP against the real policies
//! (`ResourcePolicy`, `PanelPolicy` in `crates/admin/src/auth.rs`). The table is the spec;
//! `docs/auth.md` shows the same one. Change a policy → change this table, in the same commit.
//!
//! Uses the `settings` resource, which every preset has.
#![cfg(not(feature = "headless"))] // the panel's role matrix: no panel in a headless build

use laravel::testing::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Act {
    /// Enter the panel (`PanelPolicy::enter`).
    Enter,
    /// List records (`ResourcePolicy::view_any`).
    List,
    /// Create a record (`ResourcePolicy::create`).
    Create,
    /// Update a record (`ResourcePolicy::update`).
    Update,
    /// Delete a record (`ResourcePolicy::delete`).
    Delete,
    /// Content types screen (`PanelPolicy::manage_content_types`).
    ContentTypes,
}

use Act::*;

/// `(role, action, allowed)`. A role the panel does not know gets nothing.
const MATRIX: &[(&str, Act, bool)] = &[
    ("admin", Enter, true),
    ("admin", List, true),
    ("admin", Create, true),
    ("admin", Update, true),
    ("admin", Delete, true),
    ("admin", ContentTypes, true),
    ("editor", Enter, true),
    ("editor", List, true),
    ("editor", Create, true),
    ("editor", Update, true),
    ("editor", Delete, false),
    ("editor", ContentTypes, false),
    ("viewer", Enter, false),
    ("viewer", List, false),
    ("viewer", Create, false),
    ("viewer", Update, false),
    ("viewer", Delete, false),
    ("viewer", ContentTypes, false),
];

fn make() -> Application {
    app::testing::configure().create()
}

async fn status(app: &Application, user: &str, act: Act, record: &str) -> u16 {
    let session = json!({ "admin.id": user });
    let response = match act {
        Enter => app.get("/admin").with_session(session).await,
        List => app.get("/admin/r/settings").with_session(session).await,
        ContentTypes => app.get("/admin/types").with_session(session).await,
        Create => {
            app.post("/admin/r/settings")
                .with_session(session)
                .form([("name", format!("new_{user}")), ("value", "1".into())])
                .await
        }
        Update => {
            app.post(format!("/admin/r/settings/{record}"))
                .with_session(session)
                .form([("name", format!("upd_{record}")), ("value", "2".into())])
                .await
        }
        Delete => {
            app.post(format!("/admin/r/settings/{record}/delete"))
                .with_session(session)
                .await
        }
    };
    response.status().as_u16()
}

async fn find(column: &str, value: &str) -> bool {
    app::data::find_by("settings", column, value)
        .await
        .unwrap()
        .is_some()
}

#[laravel::test(app = make)]
async fn roles_match_the_permission_matrix(app: Application) {
    let mut wrong = Vec::new();
    for (role, act, allowed) in MATRIX {
        let user =
            admin::auth::upsert_local_user(&format!("{role}@example.com"), role, "password", role)
                .await
                .unwrap();
        let record = app::data::insert(
            "settings",
            json!({"name": format!("key_{}", admin::util::new_id()), "value": "0"}),
        )
        .await
        .unwrap();
        let code = status(&app, &user, *act, &record).await;
        // Allowed: the page renders (200) or the action redirects (302). Denied: 403.
        let ok = if *allowed {
            code == 200 || code == 302
        } else {
            code == 403
        };
        if !ok {
            wrong.push(format!("{role} {act:?}: got {code}, allowed = {allowed}"));
        }
        // A redirect is not proof: check the write really happened (or really did not).
        let happened = match act {
            Create => find("name", &format!("new_{user}")).await,
            Update => find("name", &format!("upd_{record}")).await,
            Delete => !find("id", &record).await,
            _ => *allowed,
        };
        if happened != *allowed {
            wrong.push(format!("{role} {act:?}: write happened = {happened}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "permission matrix mismatch:\n{}",
        wrong.join("\n")
    );
}
