//! `fasty-admin`: a Filament-style admin panel for Laravel Rust, rendered with MiniJinja.
//!
//! - Declarative [`Resource`]s with a [`Form`] of [`Field`]s and a [`Table`] of [`Column`]s,
//!   [`Filter`]s and [`Action`]s, stored in plain tables.
//! - Typed saves: `Resource::input::<T>()` validates with a `#[laravel::input]` struct.
//! - Permissions: [`ResourcePolicy`] and [`PanelPolicy`] (`#[policy]`) on [`AdminUser`].
//! - Runtime content types (`content_types` + `content_records`), validated by their schema.
//! - Media library, dashboard widgets, local admin auth behind a driver switch (Authfly OIDC later).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod auth;
mod commands;
pub mod content_types;
pub mod http;
pub mod migrate;
pub mod panel;
pub mod resource;
pub mod schema;
pub mod store;
pub mod util;
pub mod values;

pub use auth::{AdminUser, PanelPolicy, RequireAdmin, ResourcePolicy};
pub use panel::{AdminPanel, Panel, PanelState, Widget};
pub use resource::Resource;
pub use schema::{Action, Choice, Column, Field, FieldType, Filter, Form, Table, choices};
pub use store::{Row, Source};
