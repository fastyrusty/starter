use laravel::config::Section;

/// Starter settings, read from the environment (or `.env`).
#[derive(Debug, Clone, Section)]
pub struct StarterConfig {
    /// Which preset this site runs: `crm`, `kanban`, `blog`, `corporate` or `shop`.
    #[env("APP_PRESET", default = "corporate")]
    pub preset: String,
    /// Site name shown in the header and the admin panel. Empty means the preset's default.
    #[env("SITE_NAME", default = "")]
    pub site_name: String,
    /// The first admin account, created by `db:seed` when no admin exists yet.
    #[env("ADMIN_EMAIL", default = "admin@example.com")]
    pub admin_email: String,
    /// Password of the first admin. Change it, or run `site admin:user <email> <password>`.
    #[env("ADMIN_PASSWORD", default = "password")]
    pub admin_password: String,
    /// Reverse proxies whose `X-Forwarded-*` headers are trusted (comma-separated IPs/CIDRs).
    /// Behind Caddy on the same host keep the default; throttling and logs then see real clients.
    #[env("TRUSTED_PROXIES", default = "127.0.0.1,::1")]
    pub trusted_proxies: String,
    /// Seed demo content on first start.
    #[env("SEED_DEMO", default = true)]
    pub seed_demo: bool,
}
