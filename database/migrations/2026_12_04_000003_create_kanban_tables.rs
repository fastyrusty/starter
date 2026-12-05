use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Preset: kanban. Boards, columns, tasks.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("boards", |table| {
            id(table);
            table.text("name");
            table.text("slug").unique();
            table.text("description").nullable();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("board_columns", |table| {
            id(table);
            table.text("board_id");
            table.text("name");
            table.big_integer("position").default(0);
            timestamps(table);

            table.foreign(["board_id"]).references("boards", ["id"]).cascade_on_delete();
            table.index(["board_id", "position"]).name("board_columns_board_index");
        })
        .await?;

    tx.schema()
        .create("tasks", |table| {
            id(table);
            table.text("board_id");
            table.text("column_id");
            table.text("title");
            table.text("description").nullable();
            table.text("priority").default("normal");
            table.text("assignee").nullable();
            table.text("due_date").nullable();
            table.big_integer("position").default(0);
            timestamps(table);

            table.foreign(["board_id"]).references("boards", ["id"]).cascade_on_delete();
            table.foreign(["column_id"]).references("board_columns", ["id"]).cascade_on_delete();
            table.index(["column_id", "position"]).name("tasks_column_index");
        })
        .await
}
