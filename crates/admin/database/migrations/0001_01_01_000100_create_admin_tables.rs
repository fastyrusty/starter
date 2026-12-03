use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    crate::migrate::run_sql(tx, include_str!("../sql/0001_admin.sql")).await
}
