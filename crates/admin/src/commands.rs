use laravel::console::{Console, command};

/// Create or update a local admin user (password is bcrypt-hashed).
///
/// The password is never a command-line argument (it would show in `ps` and shell history).
/// In a terminal the command asks for it twice; otherwise it reads the first line of stdin:
/// `printf '%s\n' "$NEW_PASSWORD" | site admin:user admin@example.com`.
#[command("admin:user")]
pub async fn admin_user(
    /// Email address to sign in with.
    email: String,
    /// Display name.
    #[arg(long, default_value = "Admin")]
    name: String,
    /// `admin` or `editor`.
    #[arg(long, default_value = "admin")]
    role: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    if !matches!(role.as_str(), "admin" | "editor") {
        console.error("The role must be admin or editor.");
        return Ok(1);
    }
    let production = laravel::config().app.env.is_production();
    let password = if console.is_interactive() {
        let first = console.password("Password").required(true).await?;
        let again = console
            .password("Repeat the password")
            .required(true)
            .await?;
        if first != again {
            console.error("The passwords do not match.");
            return Ok(1);
        }
        first
    } else {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| laravel::Error::msg(format!("could not read the password: {e}")))?;
        line.trim_end_matches(['\r', '\n']).to_owned()
    };
    if let Err(message) = check_password(&password, production) {
        console.error(message);
        return Ok(1);
    }
    let id = crate::auth::upsert_local_user(&email, &name, &password, &role).await?;
    console.success(format!("Admin user {email} ({role}) saved: {id}"));
    Ok(0)
}

/// Password rules for `admin:user`: 8+ characters; in production 12+ and not the default.
pub fn check_password(password: &str, production: bool) -> Result<(), String> {
    if password.is_empty() {
        return Err(
            "No password given. Run in a terminal, or pipe it: printf '%s\\n' \"$PW\" | site admin:user <email>"
                .into(),
        );
    }
    if password.chars().count() < 8 {
        return Err("The password must be at least 8 characters.".into());
    }
    if production && !crate::auth::strong_enough(password) {
        return Err(format!(
            "In production the password must be at least {} characters and not the default.",
            crate::auth::MIN_PRODUCTION_PASSWORD
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_password;

    #[test]
    fn production_rejects_weak_and_default_passwords() {
        assert!(check_password("", false).is_err());
        assert!(check_password("short", false).is_err());
        assert!(check_password("password", false).is_ok());
        assert!(check_password("password", true).is_err());
        assert!(check_password("elevenchars", true).is_err());
        assert!(check_password("a-long-passphrase", true).is_ok());
    }
}
