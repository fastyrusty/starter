use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    admin::migrate::run_sql(tx, include_str!("../sql/corporate.sql")).await
}
