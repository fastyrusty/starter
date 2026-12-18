//! Application configuration read from environment variables.

use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct StarterConfig {
    #[env("SITE_NAME", default = "")]
    pub site_name: String,
    #[env("ADMIN_ENABLED", default = true)]
    pub admin_enabled: bool,
    #[env("TRUSTED_PROXIES", default = "")]
    pub trusted_proxies: String,
}
