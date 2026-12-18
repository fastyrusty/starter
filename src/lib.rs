//! fastyrusty/starter — Entity v3 (urn:smarty-cab:entity:3) CMS starter.

#[cfg(not(feature = "headless"))]
pub mod admin;
pub mod api;
pub mod app;
pub mod auth;
pub mod boot;
pub mod commands;
pub mod config;
pub mod http_util;
pub mod tokens;
pub mod web;

#[path = "../database/seeders/mod.rs"]
pub mod seeders;

pub use app::{configure, create};
