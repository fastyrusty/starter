//! Process setup before Laravel starts: flags → environment, data directory, app key,
//! local-friendly defaults, and the automatic `migrate` + `db:seed` before serving.
//!
//! Everything here only fills variables that are not already set, so `.env`, systemd and
//! container environments always win.

use std::path::{Path, PathBuf};

#[expect(
    unsafe_code,
    reason = "set_var before any thread starts; the only unsafe in the starter"
)]
fn set_default(key: &str, value: impl AsRef<str>) {
    if std::env::var_os(key).is_none() {
        // SAFETY: called from `main` before any thread is started.
        unsafe { std::env::set_var(key, value.as_ref()) };
    }
}

#[expect(
    unsafe_code,
    reason = "set_var before any thread starts; the only unsafe in the starter"
)]
fn set(key: &str, value: impl AsRef<str>) {
    // SAFETY: called from `main` before any thread is started.
    unsafe { std::env::set_var(key, value.as_ref()) };
}

/// `.env` is read by Laravel itself, but the values below are needed earlier (data dir, port).
fn read_dotenv(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(".env").ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key)
            .then(|| v.trim().trim_matches('"').to_owned())
            .filter(|v| !v.is_empty())
    })
}

fn env_or_dotenv(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| read_dotenv(key))
}

/// Where the SQLite file, uploads and the generated app key live.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = env_or_dotenv("APP_DATA_DIR") {
        return PathBuf::from(dir);
    }
    // A checkout (Cargo.toml next to the process) keeps data inside the project.
    if Path::new("Cargo.toml").exists() {
        return PathBuf::from("storage/app");
    }
    let slug = env_or_dotenv("APP_SLUG").unwrap_or_else(|| "fastyrusty-site".into());
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or(home)
            .join(slug)
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support").join(slug)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join(slug)
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Write a secret file readable only by its owner (mode 0600 on Unix). An existing file is
/// replaced, and its mode is tightened too.
pub fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

fn ensure_app_key(dir: &Path) -> Result<(), String> {
    if env_or_dotenv("APP_KEY").is_some() {
        return Ok(());
    }
    let path = dir.join("app.key");
    let key = match std::fs::read_to_string(&path) {
        Ok(key) if !key.trim().is_empty() => key.trim().to_owned(),
        _ => {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes)
                .map_err(|e| format!("could not generate an app key: {e}"))?;
            let key = format!("base64:{}", base64(&bytes));
            write_private(&path, &key)
                .map_err(|e| format!("could not write {}: {e}", path.display()))?;
            key
        }
    };
    set("APP_KEY", key);
    Ok(())
}

/// Parse our flags, set defaults, run migrations when about to serve. Returns the remaining args.
pub fn prepare(args: &[String]) -> Result<Vec<String>, String> {
    let mut rest = Vec::new();
    let mut iter = args.iter().skip(1);
    let mut dev = false;
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_owned(), Some(v.to_owned())),
            _ => (arg.clone(), None),
        };
        let env_key = match flag.as_str() {
            "--preset" => Some("APP_PRESET"),
            "--port" => Some("SERVER_PORT"),
            "--host" => Some("SERVER_HOST"),
            "--data-dir" => Some("APP_DATA_DIR"),
            _ => None,
        };
        match env_key {
            Some(key) => {
                let value = inline
                    .or_else(|| iter.next().cloned())
                    .ok_or_else(|| format!("{flag} needs a value"))?;
                set(key, value);
            }
            None if rest.is_empty() && arg == "dev" => dev = true,
            None => rest.push(arg.clone()),
        }
    }
    if let Some(port) = std::env::var("PORT").ok().filter(|p| !p.is_empty()) {
        set_default("SERVER_PORT", port);
    }
    if dev {
        set_default("APP_ENV", "local");
        set_default("APP_DEBUG", "true");
        set("SERVER_HOST", "127.0.0.1");
    }

    let dir = data_dir();
    std::fs::create_dir_all(dir.join("media"))
        .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let dir = std::path::absolute(&dir).unwrap_or(dir);
    set("APP_DATA_DIR", dir.to_string_lossy());
    let db = dir
        .join("database.sqlite")
        .to_string_lossy()
        .replace('\\', "/");
    if env_or_dotenv("DATABASE_URL").is_none() {
        set(
            "DATABASE_URL",
            format!("sqlite://{db}?mode=rwc&journal_mode=wal&busy_timeout=5000"),
        );
        set_default("DB_CONNECTION", "sqlite");
    }
    ensure_app_key(&dir)?;
    // Production answers only the host in APP_URL; default it to the local address.
    if env_or_dotenv("APP_URL").is_none() {
        let port = env_or_dotenv("SERVER_PORT").unwrap_or_else(|| "8000".into());
        set("APP_URL", format!("http://localhost:{port}"));
    }
    for (key, value) in [
        ("APP_NAME", "FastyRusty"),
        ("SERVER_HOST", "127.0.0.1"),
        ("SESSION_DRIVER", "database"),
        ("CACHE_STORE", "memory"),
        ("QUEUE_CONNECTION", "sync"),
        ("MAIL_MAILER", "log"),
        ("LOG_CHANNEL", "stderr"),
    ] {
        if read_dotenv(key).is_none() {
            set_default(key, value);
        }
    }

    let serving = rest.is_empty() || rest[0] == "serve";
    let auto = env_or_dotenv("AUTO_MIGRATE")
        .map(|v| v != "false" && v != "0")
        .unwrap_or(true);
    if serving && auto && std::env::var_os("FASTY_CHILD").is_none() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        for command in [vec!["migrate", "--force"], vec!["db:seed", "--force"]] {
            let status = std::process::Command::new(&exe)
                .args(&command)
                .env("FASTY_CHILD", "1")
                .status()
                .map_err(|e| format!("could not run {command:?}: {e}"))?;
            if !status.success() {
                return Err(format!(
                    "`{}` failed; fix it or set AUTO_MIGRATE=false",
                    command.join(" ")
                ));
            }
        }
    }
    Ok(rest)
}

/// Laravel reads `std::env::args` itself, so when our flags were present, replace the process
/// with one that has only Laravel's arguments (`exec` on Unix keeps the PID for supervisors).
pub fn reexec_if_needed(original: &[String], rest: &[String]) -> Option<std::process::ExitCode> {
    if original.len() == rest.len() + 1 {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let mut command = std::process::Command::new(exe);
    command.args(rest).env("FASTY_CHILD", "1");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let error = command.exec();
        eprintln!("could not restart: {error}");
        Some(std::process::ExitCode::FAILURE)
    }
    #[cfg(not(unix))]
    {
        let status = command.status().ok()?;
        Some(std::process::ExitCode::from(
            status.code().unwrap_or(1) as u8
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"f"), "Zg==");
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fasty-boot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.key");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, "secret").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "secret");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
