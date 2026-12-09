use laravel::db::seeder;

use crate::config::StarterConfig;
use crate::presets::{self, Preset};

/// `site db:seed`: the first admin account (not in a `headless` build), then the preset's demo
/// data. Safe to run again.
///
/// In production (`APP_ENV=production`) the built-in default password is never used: when
/// `ADMIN_PASSWORD` is unset, `password` or shorter than 12 characters, the first admin gets a
/// random password, written to `$APP_DATA_DIR/initial-admin-password` (mode 0600) instead of
/// the log. Change it with `site admin:user <email>` and delete the file.
#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    let (demo, preset) = {
        let config = laravel::config();
        let starter = config.section::<StarterConfig>();
        (starter.seed_demo, Preset::from_config(starter))
    };
    // A headless build has no panel to sign in to: no first admin (`site admin:user` still
    // creates one, e.g. for a later full build on the same database).
    #[cfg(not(feature = "headless"))]
    first_admin().await?;
    if demo {
        presets::seed(preset).await?;
    }
    Ok(())
}

#[cfg(not(feature = "headless"))]
async fn first_admin() -> laravel::Result<()> {
    let (email, password, production) = {
        let config = laravel::config();
        let starter = config.section::<StarterConfig>();
        (
            starter.admin_email.clone(),
            starter.admin_password.clone(),
            config.app.env.is_production(),
        )
    };
    if !crate::data::has_rows("admin_users").await? {
        let password = if production && !admin::auth::strong_enough(&password) {
            generated_admin_password(&email)?
        } else {
            password
        };
        admin::auth::upsert_local_user(&email, "Admin", &password, "admin").await?;
    }
    Ok(())
}

/// A random first-admin password, saved next to the database for the operator to read once.
#[cfg(not(feature = "headless"))]
fn generated_admin_password(email: &str) -> laravel::Result<String> {
    let password = random_password(24)?;
    let dir = std::env::var_os("APP_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::boot::data_dir);
    let path = dir.join("initial-admin-password");
    crate::boot::write_private(&path, &format!("{email}\n{password}\n"))
        .map_err(|e| laravel::Error::msg(format!("could not write {}: {e}", path.display())))?;
    eprintln!(
        "ADMIN_PASSWORD is not set to a strong value, so the first admin {email} got a random \
         password. Read it from {} (owner-only), then change it with \
         `site admin:user {email}` and delete the file.",
        path.display()
    );
    Ok(password)
}

#[cfg(not(feature = "headless"))]
fn random_password(len: usize) -> laravel::Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut out = String::with_capacity(len);
    while out.len() < len {
        let mut bytes = [0u8; 64];
        getrandom::fill(&mut bytes)
            .map_err(|e| laravel::Error::msg(format!("no random source: {e}")))?;
        // Rejection sampling keeps every character equally likely.
        let limit = 256 - 256 % ALPHABET.len();
        for byte in bytes {
            if usize::from(byte) < limit && out.len() < len {
                out.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
            }
        }
    }
    Ok(out)
}

#[cfg(all(test, not(feature = "headless")))]
mod tests {
    #[test]
    fn random_passwords_are_long_and_unambiguous() {
        let a = super::random_password(24).unwrap();
        let b = super::random_password(24).unwrap();
        assert_eq!(a.len(), 24);
        assert_ne!(a, b);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() && !"0O1lI".contains(c))
        );
        assert!(admin::auth::strong_enough(&a));
    }
}
