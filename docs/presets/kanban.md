# Preset: kanban

A task manager: boards, columns and tasks, with drag and drop between columns.

Run: `make dev PRESET=kanban` · code: `src/presets/kanban.rs` (+ `board.rs`) · views:
`resources/views/app/` · schema: `database/migrations/2026_12_04_000003_create_kanban_tables.rs`.

## Pages

| URL | Content |
|---|---|
| `/` | public landing page |
| `/app` | boards (admin login required) |
| `/app/boards/{slug}` | the board; drag cards, add a card at the bottom of a column |
| `POST /app/boards/{slug}/tasks` | `QuickTask {column_id, title}` |
| `POST /app/tasks/move` | JSON `{task, column, position}` (`MoveInput`); the column must belong to the task's board |

Drag and drop is vanilla JS in `crates/ui/public/ui.js` (`data-kanban*` attributes); a failed
save reloads the page so the board shows the stored order. Keyboard: each card has move
buttons (previous/next column, up, down), and Alt+arrow keys move the focused card; a live
region announces the new place. Moves are saved in one transaction (`data::move_to`).

## Admin

Boards (slug, description), Columns (board relation, position), Tasks (`TaskInput`: board,
column, Markdown description, priority low/normal/high/urgent, assignee, due date).
Widgets: boards, tasks, urgent tasks.

## Notes

Anyone who can sign in to the admin can use every board. For per-user boards, add an
`owner_id` column and filter by `admin_user` in the handlers.
