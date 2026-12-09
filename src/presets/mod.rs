//! Presets. Each module adds admin resources (`panel`), public routes (`routes`) and demo data
//! (`seed`). The running preset comes from `APP_PRESET` (or `--preset`). A preset's Cargo
//! feature can be switched off; `scripts/export-preset.sh` removes the others entirely.

use admin::RequireAdmin;
#[cfg(not(feature = "headless"))]
use admin::{Column, Field, Form, Panel, Resource, Table};
#[cfg(not(feature = "headless"))]
use laravel::config::Config;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::config::StarterConfig;
use crate::site::NavItem;

#[cfg(feature = "blog")]
pub mod blog;
#[cfg(any(feature = "kanban", feature = "crm"))]
pub mod board;
#[cfg(feature = "corporate")]
pub mod corporate;
#[cfg(feature = "crm")]
pub mod crm;
#[cfg(feature = "kanban")]
pub mod kanban;
#[cfg(feature = "shop")]
pub mod shop;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Crm,
    Kanban,
    Blog,
    Corporate,
    Shop,
}

/// A shop cart line kept in the session.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CartLine {
    pub product_id: String,
    pub quantity: i64,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Preset::Crm,
        Preset::Kanban,
        Preset::Blog,
        Preset::Corporate,
        Preset::Shop,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Preset::Crm => "crm",
            Preset::Kanban => "kanban",
            Preset::Blog => "blog",
            Preset::Corporate => "corporate",
            Preset::Shop => "shop",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.as_str() == value.trim().to_lowercase())
    }

    pub fn compiled(self) -> bool {
        match self {
            Preset::Crm => cfg!(feature = "crm"),
            Preset::Kanban => cfg!(feature = "kanban"),
            Preset::Blog => cfg!(feature = "blog"),
            Preset::Corporate => cfg!(feature = "corporate"),
            Preset::Shop => cfg!(feature = "shop"),
        }
    }

    /// The preset in `APP_PRESET`. Panics at boot with a clear message when it is unknown.
    pub fn from_config(config: &StarterConfig) -> Self {
        let preset = Self::parse(&config.preset).unwrap_or_else(|| {
            panic!(
                "APP_PRESET=`{}` is not a preset; use crm, kanban, blog, corporate or shop",
                config.preset
            )
        });
        assert!(
            preset.compiled(),
            "the `{}` preset is not compiled into this binary",
            preset.as_str()
        );
        preset
    }

    pub fn current() -> Self {
        let config = laravel::config();
        Self::from_config(config.section::<StarterConfig>())
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Preset::Crm => "Fasty CRM",
            Preset::Kanban => "Fasty Tasks",
            Preset::Blog => "Fasty Blog",
            Preset::Corporate => "Fasty Studio",
            Preset::Shop => "Fasty Shop",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Preset::Crm => "Contacts, companies and a deals pipeline in one binary.",
            Preset::Kanban => "Boards, columns and drag-and-drop tasks.",
            Preset::Blog => "Notes on building fast sites with Rust.",
            Preset::Corporate => "We design and build fast, reliable websites.",
            Preset::Shop => "Small catalog, honest prices, no payment needed for the demo.",
        }
    }

    pub fn nav(self) -> &'static [NavItem] {
        match self {
            Preset::Crm => &[
                NavItem {
                    label: "Home",
                    url: "/",
                },
                NavItem {
                    label: "Pipeline",
                    url: "/app",
                },
            ],
            Preset::Kanban => &[
                NavItem {
                    label: "Home",
                    url: "/",
                },
                NavItem {
                    label: "Boards",
                    url: "/app",
                },
            ],
            Preset::Blog => &[
                NavItem {
                    label: "Posts",
                    url: "/",
                },
                NavItem {
                    label: "Categories",
                    url: "/categories",
                },
            ],
            Preset::Corporate => &[
                NavItem {
                    label: "Home",
                    url: "/",
                },
                NavItem {
                    label: "Services",
                    url: "/services",
                },
                NavItem {
                    label: "Cases",
                    url: "/cases",
                },
                NavItem {
                    label: "Team",
                    url: "/team",
                },
                NavItem {
                    label: "Contact",
                    url: "/contact",
                },
            ],
            Preset::Shop => &[
                NavItem {
                    label: "Catalog",
                    url: "/",
                },
                NavItem {
                    label: "Cart",
                    url: "/cart",
                },
            ],
        }
    }
}

/// Build the admin panel for the configured preset (not in a `headless` build).
#[cfg(not(feature = "headless"))]
pub fn panel(config: &Config) -> Panel {
    let starter = config.section::<StarterConfig>();
    let preset = Preset::from_config(starter);
    let brand = if starter.site_name.is_empty() {
        preset.default_name()
    } else {
        starter.site_name.as_str()
    };
    let panel = Panel::new(brand).link("View site", "/", "globe");
    let panel = match preset {
        #[cfg(feature = "crm")]
        Preset::Crm => crm::panel(panel),
        #[cfg(feature = "kanban")]
        Preset::Kanban => kanban::panel(panel),
        #[cfg(feature = "blog")]
        Preset::Blog => blog::panel(panel),
        #[cfg(feature = "corporate")]
        Preset::Corporate => corporate::panel(panel),
        #[cfg(feature = "shop")]
        Preset::Shop => shop::panel(panel),
        #[allow(unreachable_patterns)]
        _ => unreachable!("checked by Preset::from_config"),
    };
    panel.resource(settings_resource())
}

#[cfg(not(feature = "headless"))]
fn settings_resource() -> Resource {
    Resource::table("settings")
        .label("Setting", "Settings")
        .icon("settings")
        .group("System")
        .sort(100)
        .title("name")
        .form(
            Form::new().fields([
                Field::text("name")
                    .required()
                    .unique()
                    .max_length(80)
                    .help("Key, e.g. contact_email"),
                Field::textarea("value").wide(),
            ]),
        )
        .columns(
            Table::new()
                .column(Column::text("name").sortable().searchable())
                .column(Column::text("value").searchable())
                .sort("name", false),
        )
}

/// Middleware for logged-in app pages outside `/admin` (pipeline, boards).
pub fn require_admin() -> RequireAdmin {
    RequireAdmin {
        login_path: "/admin/login".into(),
    }
}

pub fn routes(route: &mut Router, preset: Preset) {
    crate::site::routes(route);
    match preset {
        #[cfg(feature = "crm")]
        Preset::Crm => crm::routes(route),
        #[cfg(feature = "kanban")]
        Preset::Kanban => kanban::routes(route),
        #[cfg(feature = "blog")]
        Preset::Blog => blog::routes(route),
        #[cfg(feature = "corporate")]
        Preset::Corporate => corporate::routes(route),
        #[cfg(feature = "shop")]
        Preset::Shop => shop::routes(route),
        #[allow(unreachable_patterns)]
        _ => {}
    }
}

/// Demo data for the preset. Each seeder checks for existing rows first.
pub async fn seed(preset: Preset) -> laravel::Result<()> {
    match preset {
        #[cfg(feature = "crm")]
        Preset::Crm => crm::seed().await,
        #[cfg(feature = "kanban")]
        Preset::Kanban => kanban::seed().await,
        #[cfg(feature = "blog")]
        Preset::Blog => blog::seed().await,
        #[cfg(feature = "corporate")]
        Preset::Corporate => corporate::seed().await,
        #[cfg(feature = "shop")]
        Preset::Shop => shop::seed().await,
        #[allow(unreachable_patterns)]
        _ => Ok(()),
    }
}
