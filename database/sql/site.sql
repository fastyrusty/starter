-- Site-wide settings (all presets). Portable SQL: SQLite and PostgreSQL.
CREATE TABLE settings (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    value TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
