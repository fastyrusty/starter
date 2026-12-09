//! FastyRusty starter: a Laravel Rust site with an embedded admin panel and five presets.
//!
//! Read `AGENTS.md` first. Layout:
//! - `app.rs` wires providers, views and routes; `boot.rs` prepares the process (flags, data dir).
//! - `presets/` holds one module per preset: admin resources, public routes, seed data.
//! - `site.rs` has the shared public pages (layout data, `/c/{type}` content pages).
//! - `ui8kit.rs` serves `/ui8kit`, a showcase of the UI8Kit registry blocks.

// The dashboard presets are apps behind the panel's login (`/app/...`); a headless build has no
// panel, so it cannot serve them.
#[cfg(all(feature = "headless", any(feature = "crm", feature = "kanban")))]
compile_error!(
    "the `headless` feature leaves the admin panel out, and the crm and kanban presets need it \
     (their /app screens sign in through /admin/login). Build headless with corporate, blog or \
     shop only: cargo build --no-default-features --features headless,blog"
);

mod app;
pub mod boot;
pub mod config;
pub mod data;
pub mod presets;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod site;
pub mod testing;
pub mod ui8kit;

pub use app::{configure, create, managed_site};
