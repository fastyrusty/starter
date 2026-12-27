//! Process setup before Laravel starts: .env -> flags -> env, data dir, app key, SQLite default.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[expect(
    unsafe_code,
    reason = "set_var before any thread starts; the only unsafe in the starter"
)]
fn set_default(key: &str, value: impl AsRef<str>) {
    if std::env::var_os(key).is_none() {
        // SAFETY: called from main before any thread is started.
        unsafe { std::env::set_var(key, value.as_ref()) };
    }
}

#[expect(
    unsafe_code,
    reason = "set_var before any thread starts; the only unsafe in the starter"
)]
fn set(key: &str, value: impl AsRef<str>) {
    // SAFETY: called from main before any thread is started.
    unsafe { std::env::set_var(key, value.as_ref()) };
}

/// Load the working directory's .env before applying starter defaults.
/// Existing process variables win, and the first assignment of a key in the file wins,
/// matching Laravel. Only the binary's startup calls this; in-process tests do not.
fn load_dotenv() -> Result<(), String> {
    let contents = match std::fs::read_to_string(".env") {
        Ok(contents) => contents,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!(".env can't be read: {e}")),
    };
    let contents = contents.strip_prefix('\u{feff}').unwrap_or(&contents);
    let mut vars = Vec::new();
    for item in dotenvy::from_read_iter(contents.as_bytes()) {
        // Do not include parser details: they can contain the original line and its secrets.
        let (key, value) = item.map_err(|_| ".env can't be parsed: invalid syntax".to_owned())?;
        if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
            return Err(".env contains an invalid environment variable".to_owned());
        }
        vars.push((key, value));
    }
    for (key, value) in vars {
        set_default(&key, value);
    }
    Ok(())
}

pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("APP_DATA_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    if Path::new("Cargo.toml").exists() {
        return PathBuf::from("storage/app");
    }
    PathBuf::from("data")
}

fn ensure_app_key(dir: &Path) -> Result<String, String> {
    let key_file = dir.join(".app_key");
    if let Ok(existing) = std::fs::read_to_string(&key_file) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_owned());
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("rng error: {e}"))?;
    let mut hex = String::from("base64:");
    hex.push_str(&base64_encode(&bytes));
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&key_file, &hex);
    Ok(hex)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Parse starter flags (--port, --host, --data-dir) into environment variables.
pub fn prepare(args: &[String]) -> Result<Vec<String>, String> {
    load_dotenv()?;
    let mut rest = Vec::new();
    if let Some(first) = args.first() {
        rest.push(first.clone());
    }
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--port" if i + 1 < args.len() => {
                set("SERVER_PORT", &args[i + 1]);
                i += 2;
            }
            "--host" if i + 1 < args.len() => {
                set("SERVER_HOST", &args[i + 1]);
                i += 2;
            }
            "--data-dir" if i + 1 < args.len() => {
                set("APP_DATA_DIR", &args[i + 1]);
                i += 2;
            }
            other => {
                rest.push(other.to_owned());
                i += 1;
            }
        }
    }

    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);

    if std::env::var("APP_KEY").unwrap_or_default().is_empty() {
        let key = ensure_app_key(&dir)?;
        set("APP_KEY", key);
    }

    set_default("APP_ENV", "local");
    set_default("SESSION_DRIVER", "database");
    set_default("CACHE_STORE", "memory");
    if std::env::var("DATABASE_URL").unwrap_or_default().is_empty() {
        let db_path = dir.join("database.sqlite");
        if !db_path.exists() {
            let _ = std::fs::File::create(&db_path);
        }
        set_default("DB_CONNECTION", "sqlite");
        // An empty DATABASE_URL (as in .env.example) also means "use the default SQLite file".
        set("DATABASE_URL", format!("sqlite://{}", db_path.display()));
    }

    Ok(rest)
}

/// If invoked with no subcommand, run `migrate` + `seed` then re-exec as `serve`.
pub fn reexec_if_needed(args: &[String], rest: &[String]) -> Option<ExitCode> {
    if rest.len() > 1 {
        return None;
    }
    let exe = args.first()?;
    for sub in ["migrate", "seed"] {
        let status = Command::new(exe).arg(sub).status().ok()?;
        if !status.success() {
            return Some(ExitCode::FAILURE);
        }
    }
    let status = Command::new(exe).arg("serve").status().ok()?;
    Some(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
