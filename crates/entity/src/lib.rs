//! Entity v3 (`urn:smarty-cab:entity:3`) engine for `fastyrusty/starter`.

#![forbid(unsafe_code)]

pub mod ddl;
pub mod model;
pub mod portable;
pub mod store;
pub mod validate;

use std::sync::OnceLock;

pub use ddl::{Engine, Projection, entity_meta_ddl, project};
pub use model::{Collection, EnumOption, Field, Index, LoadedModel, Model, SCHEMA_URI, snake_case};
pub use portable::{
    MAX_SAFE_INT, MIN_SAFE_INT, canonical_json, check_portable, digest_json, parse_portable_json,
};
pub use store::{
    BindReport, DynamicRow, ListParams, ListResult, active_engine, bind, count, create, delete,
    find_by, get, get_singleton, list, migrate_in_tx, new_ulid, now_utc, patch,
};
pub use validate::{WriteMode, validate_record, validate_scalar_value};

/// Raw JSON of the embedded reference CMS model (`entity/starter-cms.entity.json`).
pub const STARTER_CMS_JSON: &str = include_str!("../../../entity/starter-cms.entity.json");

static EMBEDDED: OnceLock<LoadedModel> = OnceLock::new();

/// Return the validated, fingerprinted embedded `starter-cms.entity.json` model.
pub fn embedded_model() -> &'static LoadedModel {
    EMBEDDED.get_or_init(|| match LoadedModel::from_json_str(STARTER_CMS_JSON) {
        Ok(m) => m,
        Err(e) => panic!("embedded starter-cms.entity.json is invalid: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_starter_cms_matches_canonical_fingerprint_v3() {
        let loaded = embedded_model();
        assert_eq!(loaded.model.version, 3);
        assert_eq!(loaded.model.name, "starterCms");
        assert_eq!(loaded.model.collections.len(), 14);
        assert_eq!(
            loaded.fingerprint,
            "3:ce34d2f6db625210ab7b8acc4fdfc582e0b1d0e87eef3dd11f999340be3c8b7f"
        );
    }

    #[test]
    fn portable_json_rejects_duplicate_keys_and_floats_and_neg_zero() {
        assert!(parse_portable_json(r#"{"a":1,"a":2}"#).is_err());
        assert!(parse_portable_json(r#"{"a":-0}"#).is_err());
        assert!(parse_portable_json(r#"{"a":1.0}"#).is_err());
        assert!(parse_portable_json(r#"{"a":1e5}"#).is_err());
        assert!(parse_portable_json(r#"{"a":9007199254740992}"#).is_err());
        assert!(parse_portable_json(r#"{"a":9007199254740991}"#).is_ok());
    }

    #[test]
    fn generates_sqlite_and_postgres_ddl_for_starter_cms() {
        let loaded = embedded_model();
        let sqlite = project(&loaded.model, Engine::Sqlite);
        assert!(sqlite.is_ok(), "sqlite projection failed: {sqlite:?}");
        let pg = project(&loaded.model, Engine::Postgres);
        assert!(pg.is_ok(), "postgres projection failed: {pg:?}");
        if let Ok(p) = sqlite {
            assert_eq!(p.tables.len(), 14);
            assert_eq!(p.joins.len(), 1);
            let sql = p.to_sql(Engine::Sqlite);
            assert!(sql.contains("typeof(\"size_bytes\") = 'integer'"));
            assert!(sql.contains("CREATE TABLE \"post_tags\""));
        }
    }
    #[test]
    fn postgres_boolean_columns_use_bigint() {
        let loaded = embedded_model();
        let pg = project(&loaded.model, Engine::Postgres).expect("postgres projection");
        let sql = pg.to_sql(Engine::Postgres);
        assert!(
            !sql.contains("SMALLINT"),
            "postgres boolean columns must use BIGINT per v3/field-types.json, not SMALLINT"
        );
        assert!(sql.contains("\"shop_enabled\" BIGINT NOT NULL DEFAULT 0 CHECK (\"shop_enabled\" IN (0,1))"));
        assert!(sql.contains("\"featured\" BIGINT NOT NULL DEFAULT 0 CHECK (\"featured\" IN (0,1))"));
        assert!(sql.contains("\"open_in_new_tab\" BIGINT NOT NULL DEFAULT 0 CHECK (\"open_in_new_tab\" IN (0,1))"));
    }
}
