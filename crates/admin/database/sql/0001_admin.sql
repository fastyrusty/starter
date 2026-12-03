-- fasty-admin core schema. Portable SQL: runs unchanged on SQLite and PostgreSQL.
-- Ids are ULID text, timestamps ISO-8601 UTC text, booleans 0/1 integers, JSON documents text.

CREATE TABLE admin_users (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL DEFAULT 'editor',
    provider TEXT NOT NULL DEFAULT 'local',
    external_id TEXT UNIQUE,
    password_hash TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE content_types (
    id TEXT PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    icon TEXT NOT NULL DEFAULT 'database',
    fields_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE content_records (
    id TEXT PRIMARY KEY,
    type_id TEXT NOT NULL REFERENCES content_types (id) ON DELETE CASCADE,
    title TEXT NOT NULL DEFAULT '',
    slug TEXT,
    status TEXT NOT NULL DEFAULT 'draft',
    data_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX content_records_type_status_index ON content_records (type_id, status);

CREATE UNIQUE INDEX content_records_type_slug_unique ON content_records (type_id, slug);

CREATE TABLE media (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    original_name TEXT NOT NULL DEFAULT '',
    mime TEXT NOT NULL DEFAULT '',
    size INTEGER NOT NULL DEFAULT 0,
    alt TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
