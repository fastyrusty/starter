# Laravel Rust 0.1.6: gaps and workarounds

Things the starter works around. Re-check them when upgrading `laravel-rust`.

| Gap | Workaround here |
|---|---|
| App views (`resources/views`) and `public/` are read from disk by default | Templates and CSS/JS are embedded with `laravel::embed!`: view namespaces (`site::`, `admin::`, `ui::`) and `routing().assets("ui", ..)` served at `/vendor/ui/...` |
| The CLI has no hook to run migrations before `serve` | `boot.rs` re-runs the binary with `migrate --force` and `db:seed --force` before serving (`AUTO_MIGRATE=false` to skip) |
| `Application::run()` parses `std::env::args` itself, so custom flags would be rejected | `boot.rs` turns `--preset/--port/--host/--data-dir` and `dev` into environment variables, then `exec`s itself with the remaining Laravel arguments (Unix; a child process on Windows) |
| No default data directory or generated `APP_KEY` for a downloaded binary | `boot.rs` picks a per-OS data dir, derives `DATABASE_URL`, and stores a random key in `$APP_DATA_DIR/app.key` |
| Migrations are Rust code only | `admin::migrate::run_sql` runs plain `.sql` files, so the schema stays portable and readable |
| The model layer expects integer ids and its own auth guard | Generic `db::table` builder + a JSON `Row` (`FromRow`) with ULID text ids; the panel has its own session-based `AdminUser` with `Authorizable` policies |
| A package built without a database driver feature does not compile (`AnyTransaction` is non-exhaustive) | `fasty-admin` has a default `sqlite` feature (`postgres` optional) |
| `laravel::config()` returns a temporary; `section()` borrows it | Bind it first: `let config = laravel::config(); let s = config.section::<T>();` |
| `sqlx` requires `SqlSafeStr` for raw SQL | `laravel::db::sqlx::AssertSqlSafe` in `run_sql` (only for migration files from the repo) |
| View names must use dots (`site::blog.show`), not slashes | Documented in `AGENTS.md` and rules |
| A view data key named `attributes` hides the `attributes()` helper and fails rendering | Renamed (`specs`) and documented |
| MiniJinja imports are per template | Every template and include imports `ui::components` itself |
| Production rejects hosts other than `APP_URL` with 400 | `boot.rs` sets `APP_URL=http://localhost:<port>` when unset; deploy docs say to set it |
| Content-type records cannot be filtered in SQL without JSON functions | Filtering/sorting of runtime content types happens in Rust (fine for thousands of records); use a real table for more |
| No built-in image processing | Media are stored as uploaded |
