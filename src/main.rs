//! `site` — one binary: Entity v3 CMS, REST API, MCP, Admin Panel, migrations and CLI.

use std::process::ExitCode;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let rest = match app::boot::prepare(&args) {
        Ok(rest) => rest,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(code) = app::commands::try_run(&rest) {
        return code;
    }
    if let Some(code) = app::boot::reexec_if_needed(&args, &rest) {
        return code;
    }
    app::configure().run()
}
