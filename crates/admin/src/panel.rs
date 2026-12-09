//! The panel: resources, dashboard widgets and navigation, registered as a service provider.
//! Not compiled with the `headless` feature; register [`crate::AdminCore`] in every build.

use std::sync::Arc;

use laravel::config::Config;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use serde::Serialize;

use crate::resource::{BoxFuture, Resource};
use crate::store::Source;

/// A dashboard widget. Each is an async function, so it can count, sum or query anything.
#[derive(Clone)]
pub enum Widget {
    /// Rows in a resource.
    Count {
        /// Widget title.
        label: String,
        /// Resource slug.
        resource: String,
    },
    /// Any async value, e.g. a sum or a count with a filter.
    Custom {
        /// Widget title.
        label: String,
        /// Computes the value shown on the dashboard.
        value: Arc<dyn Fn() -> BoxFuture<'static, laravel::Result<String>> + Send + Sync>,
    },
}

impl Widget {
    /// A widget counting the rows of the resource with this slug.
    pub fn count(label: &str, resource: &str) -> Self {
        Widget::Count {
            label: label.into(),
            resource: resource.into(),
        }
    }
    /// A widget showing what `value` returns (`Widget::stat("Revenue", || async { .. })`).
    pub fn stat<F, Fut>(label: &str, value: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = laravel::Result<String>> + Send + 'static,
    {
        Widget::Custom {
            label: label.into(),
            value: Arc::new(move || Box::pin(value())),
        }
    }
}

/// An extra link in the panel sidebar.
#[derive(Clone, Debug, Serialize)]
pub struct NavLink {
    /// Link text.
    pub label: String,
    /// Target URL.
    pub url: String,
    /// Icon name from `ui::icons`.
    pub icon: String,
}

/// The admin panel: resources, dashboard widgets, links. Built once at boot by [`AdminPanel`].
#[derive(Clone)]
pub struct Panel {
    /// Name in the sidebar and page titles.
    pub brand: String,
    /// Mount path, `/admin`.
    pub path: String,
    /// Resources in sidebar order.
    pub resources: Vec<Arc<Resource>>,
    /// Dashboard widgets.
    pub widgets: Vec<Widget>,
    /// Extra sidebar links.
    pub links: Vec<NavLink>,
    /// Whether `/admin/types` (runtime content types) is shown.
    pub content_types: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            brand: "Admin".into(),
            path: "/admin".into(),
            resources: Vec::new(),
            widgets: Vec::new(),
            links: Vec::new(),
            content_types: true,
        }
    }
}

impl Panel {
    /// A panel with this brand at `/admin`.
    pub fn new(brand: &str) -> Self {
        Self {
            brand: brand.into(),
            ..Self::default()
        }
    }
    /// Add a resource (sidebar order: `group`, then `sort`).
    pub fn resource(mut self, resource: Resource) -> Self {
        assert!(
            !self.resources.iter().any(|r| r.slug == resource.slug),
            "two admin resources use the slug `{}`",
            resource.slug
        );
        self.resources.push(Arc::new(resource));
        self
    }
    /// Add a dashboard widget.
    pub fn widget(mut self, widget: Widget) -> Self {
        self.widgets.push(widget);
        self
    }
    /// An extra sidebar link, such as the public site or an app screen.
    pub fn link(mut self, label: &str, url: &str, icon: &str) -> Self {
        self.links.push(NavLink {
            label: label.into(),
            url: url.into(),
            icon: icon.into(),
        });
        self
    }
    /// Hide the runtime content type builder.
    pub fn without_content_types(mut self) -> Self {
        self.content_types = false;
        self
    }

    /// The resource with this URL slug.
    pub fn find(&self, slug: &str) -> Option<Arc<Resource>> {
        self.resources.iter().find(|r| r.slug == slug).cloned()
    }

    /// Tables behind code-defined resources (not content types).
    pub fn table_names(&self) -> Vec<String> {
        self.resources
            .iter()
            .filter_map(|r| match &r.source {
                Source::Table(t) => Some(t.clone()),
                Source::Records { .. } => None,
            })
            .collect()
    }
}

/// The panel as a container service; inject with `Inject<PanelState>`.
#[derive(Clone)]
pub struct PanelState(pub Arc<Panel>);

impl std::ops::Deref for PanelState {
    type Target = Panel;
    fn deref(&self) -> &Panel {
        &self.0
    }
}

type Build = Arc<dyn Fn(&Config) -> Panel + Send + Sync>;

/// The service provider. `AdminPanel::new(|config| Panel::new("Acme").resource(..))`.
#[derive(Clone)]
pub struct AdminPanel {
    build: Build,
}

impl AdminPanel {
    /// The provider; `build` gets the config and returns the panel.
    pub fn new(build: impl Fn(&Config) -> Panel + Send + Sync + 'static) -> Self {
        Self {
            build: Arc::new(build),
        }
    }
}

impl ServiceProvider for AdminPanel {
    fn register(&self, app: &mut Registrar) {
        // `ADMIN_ENABLED=false`: no panel routes or views, `/admin` is a 404. The core
        // ([`crate::AdminCore`]: tables, `/media/{file}`, `admin:user`) stays.
        if !app.config().section::<crate::auth::AdminConfig>().enabled {
            return;
        }
        let panel = (self.build)(app.config());
        let path = panel.path.clone();
        app.instance(PanelState(Arc::new(panel)));
        app.views().namespace("admin", laravel::embed!("views"));
        app.routing()
            .web(move |route| crate::http::routes(route, &path));
    }
}
