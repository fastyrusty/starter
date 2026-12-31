//! Starter CLI commands: entity:fingerprint, entity:bind, entity:ddl, seed, admin:user, token:create.

use std::process::ExitCode;

pub fn try_run(rest: &[String]) -> Option<ExitCode> {
    let cmd = rest.get(1)?.as_str();
    match cmd {
        "entity:fingerprint" => {
            println!("{}", entity::embedded_model().fingerprint);
            Some(ExitCode::SUCCESS)
        }
        "entity:ddl" => {
            let engine = match rest.get(2).map(String::as_str).unwrap_or("sqlite") {
                "postgres" | "postgresql" => entity::Engine::Postgres,
                _ => entity::Engine::Sqlite,
            };
            match entity::project(&entity::embedded_model().model, engine) {
                Ok(proj) => {
                    print!("{}", proj.to_sql(engine));
                    Some(ExitCode::SUCCESS)
                }
                Err(e) => {
                    eprintln!("entity:ddl failed: {e}");
                    Some(ExitCode::FAILURE)
                }
            }
        }
        "entity:bind" => Some(run_async(async {
            let report = entity::bind(entity::embedded_model()).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            if report.ok {
                Ok(())
            } else {
                Err(laravel::Error::msg("schema drift detected"))
            }
        })),
        "seed" | "db:seed" => Some(run_async(async {
            crate::seeders::seed_all().await?;
            println!("Seeded Entity v3 starter CMS.");
            Ok(())
        })),
        "admin:user" => {
            let email = rest.get(2).cloned().unwrap_or_default();
            let password = rest.get(3).cloned().unwrap_or_default();
            let role = rest.get(4).cloned().unwrap_or_else(|| "admin".into());
            if email.is_empty() || password.is_empty() {
                eprintln!("usage: site admin:user <email> <password> [admin|editor]");
                return Some(ExitCode::FAILURE);
            }
            Some(run_async(async move {
                let id = crate::auth::upsert_local_user(&email, &email, &password, &role).await?;
                println!("User upserted: id={id} email={email} role={role}");
                Ok(())
            }))
        }
        "token:create" => {
            let name = rest.get(2).cloned().unwrap_or_else(|| "cli-token".into());
            let scopes: Vec<String> = rest
                .iter()
                .skip(3)
                .filter_map(|a| a.strip_prefix("--scopes="))
                .flat_map(|s| s.split(','))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            Some(run_async(async move {
                let (tok, raw) = crate::tokens::create_token(&name, &scopes, None).await?;
                println!(
                    "{}",
                    serde_json::json!({
                        "id": tok.id,
                        "name": tok.name,
                        "scopes": tok.scopes,
                        "token": raw,
                    })
                );
                Ok(())
            }))
        }
        _ => None,
    }
}

fn run_async<F>(fut: F) -> ExitCode
where
    F: std::future::Future<Output = laravel::Result<()>>,
{
    let app = crate::app::create();
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("runtime init failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    match rt.block_on(app.scope(async || fut.await)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
