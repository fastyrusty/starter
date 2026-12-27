//! Startup precedence tests run the binary in separate processes, leaving the test environment alone.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("starter-boot-{}", ulid::Ulid::new()));
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create temp dir: {e}"));
        Self(path)
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_site"));
        command
            .current_dir(&self.0)
            .env_clear()
            .env("BCRYPT_ROUNDS", "4")
            .args(args);
        for key in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command.envs(env.iter().copied());
        command.output().unwrap_or_else(|e| panic!("run site: {e}"))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn dotenv_precedes_defaults_and_process_environment_precedes_dotenv() {
    let dir = TempDir::new();
    fs::write(
        dir.0.join(".env"),
        "APP_DATA_DIR=filedata\nAPP_ENV=production\nDATABASE_URL=\nAPP_KEY=\n",
    )
    .unwrap_or_else(|e| panic!("write .env: {e}"));

    success(&dir.run(&["migrate", "--force"], &[]));
    assert!(dir.0.join("filedata/database.sqlite").exists());
    assert!(dir.0.join("filedata/.app_key").exists());
    assert!(!dir.0.join("data").exists());

    success(&dir.run(&["migrate", "--force"], &[("APP_DATA_DIR", "processdata")]));
    assert!(dir.0.join("processdata/database.sqlite").exists());

    // CLI flags still take precedence over both environment sources.
    success(&dir.run(
        &["entity:fingerprint", "--data-dir", "clidata"],
        &[("APP_DATA_DIR", "processdata")],
    ));
    assert!(dir.0.join("clidata/database.sqlite").exists());
}

#[test]
fn missing_dotenv_uses_defaults_and_malformed_dotenv_stops_startup() {
    let dir = TempDir::new();
    success(&dir.run(&["entity:fingerprint"], &[]));
    assert!(dir.0.join("data/database.sqlite").exists());

    let bad = TempDir::new();
    fs::write(bad.0.join(".env"), "APP_KEY=\"private-test-value\n")
        .unwrap_or_else(|e| panic!("write .env: {e}"));
    let output = bad.run(&["entity:fingerprint"], &[]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains(".env can't be parsed"), "{error}");
    assert!(!error.contains("private-test-value"));
    assert!(!bad.0.join("data").exists());
}
