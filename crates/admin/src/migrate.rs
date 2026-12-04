//! Run a plain `.sql` file (statements separated by `;` at line ends) inside a migration.
//! Keeps schema in portable SQL that works on SQLite and PostgreSQL alike.

use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;

/// Run every statement of `sql` in the migration's transaction.
pub async fn run_sql(tx: &mut AnyTransaction<'_>, sql: &str) -> laravel::Result<()> {
    for statement in statements(sql) {
        // The SQL comes from migration files compiled into the binary, never from input.
        tx.query(AssertSqlSafe(statement)).statement().await?;
    }
    Ok(())
}

/// Split SQL into statements on `;` at line ends, dropping `--` comment lines.
pub fn statements(sql: &str) -> Vec<String> {
    let without_comments: String = sql
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    without_comments
        .split(";\n")
        .map(|s| s.trim().trim_end_matches(';').trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_statements() {
        let s = super::statements("-- c\nCREATE TABLE a (id TEXT);\nCREATE INDEX i ON a (id);\n");
        assert_eq!(
            s,
            vec!["CREATE TABLE a (id TEXT)", "CREATE INDEX i ON a (id)"]
        );
    }
}
