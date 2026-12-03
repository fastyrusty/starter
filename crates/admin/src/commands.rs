use laravel::console::{Console, command};

/// Create or update a local admin user (password is bcrypt-hashed).
#[command("admin:user")]
pub async fn admin_user(
    /// Email address to sign in with.
    email: String,
    /// Password (min 8 characters).
    password: String,
    /// Display name.
    #[arg(long, default_value = "Admin")]
    name: String,
    /// `admin` or `editor`.
    #[arg(long, default_value = "admin")]
    role: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    if password.len() < 8 {
        console.error("The password must be at least 8 characters.");
        return Ok(1);
    }
    if !matches!(role.as_str(), "admin" | "editor") {
        console.error("The role must be admin or editor.");
        return Ok(1);
    }
    let id = crate::auth::upsert_local_user(&email, &name, &password, &role).await?;
    console.success(format!("Admin user {email} ({role}) saved: {id}"));
    Ok(0)
}
