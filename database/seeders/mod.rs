use laravel::db::seeder;

use crate::config::StarterConfig;
use crate::presets::{self, Preset};

/// `site db:seed`: the first admin account, then the preset's demo data. Safe to run again.
#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    let (email, password, demo, preset) = {
        let config = laravel::config();
        let starter = config.section::<StarterConfig>();
        (
            starter.admin_email.clone(),
            starter.admin_password.clone(),
            starter.seed_demo,
            Preset::from_config(starter),
        )
    };
    if !crate::data::has_rows("admin_users").await? {
        admin::auth::upsert_local_user(&email, "Admin", &password, "admin").await?;
    }
    if demo {
        presets::seed(preset).await?;
    }
    Ok(())
}
