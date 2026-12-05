#!/usr/bin/env python3
"""Check that the SQLite and PostgreSQL schemas built by the migrations are equivalent.

    scripts/schema-parity.py <sqlite-file> <postgres-database>     (psql reads PGHOST, PGPORT, PGUSER, PGPASSWORD)
    scripts/schema-parity.py --dump sqlite <file> | --dump pg <database>     (print the canonical schema as JSON)

Compared per table: columns (order, type, NOT NULL, default), primary key, unique and plain
indexes (by columns; index names are ignored), foreign keys with their delete/update actions.
Accepted engine differences: SQLite declares integers `integer`, PostgreSQL `bigint`; the
framework-owned `sessions` and `migrations` tables are skipped. Exits 1 on any other difference.
"""
import json, sqlite3, subprocess, sys, re

def norm_type(t):
    t = t.lower()
    t = re.sub(r"\s+", " ", t).strip()
    return {"int8": "bigint", "integer": "integer", "character varying": "varchar"}.get(t, t)

def norm_default(d):
    if d is None: return None
    d = str(d).strip()
    d = re.sub(r"::[a-z ]+(\[\])?$", "", d)   # pg casts: 'x'::text
    return d

def sqlite_dump(path):
    c = sqlite3.connect(path)
    out = {}
    tables = [r[0] for r in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' and name != 'migrations' order by 1")]
    for t in tables:
        cols = []
        pk = []
        for cid, name, typ, notnull, dflt, pkpos in c.execute(f"pragma table_info('{t}')"):
            cols.append({"name": name, "type": norm_type(typ), "notnull": bool(notnull) or bool(pkpos), "default": norm_default(dflt)})
            if pkpos: pk.append((pkpos, name))
        idx = []
        uniq = []
        for _, iname, unique, origin, partial in c.execute(f"pragma index_list('{t}')"):
            ic = [r[2] for r in c.execute(f"pragma index_info('{iname}')")]
            if origin == "pk": continue
            (uniq if unique else idx).append({"cols": ic, "origin": origin, "name": iname})
        fks = []
        for _id, seq, ref, frm, to, onu, ond, match in c.execute(f"pragma foreign_key_list('{t}')"):
            fks.append({"col": frm, "ref": f"{ref}.{to}", "on_delete": ond.lower(), "on_update": onu.lower()})
        out[t] = {"columns": cols, "pk": [n for _, n in sorted(pk)], "unique": uniq, "indexes": idx, "fks": fks}
    return out

def psql(db, q):
    r = subprocess.run(["psql", "-d", db, "-At", "-c", q], capture_output=True, text=True, check=True)
    return r.stdout.strip()

def pg_dump(db):
    out = {}
    tables = psql(db, "select tablename from pg_tables where schemaname='public' and tablename <> 'migrations' order by 1").split("\n")
    for t in tables:
        rows = psql(db, f"select column_name||'|'||data_type||'|'||is_nullable||'|'||coalesce(column_default,'<null>')||'|'||coalesce(character_maximum_length::text,'') from information_schema.columns where table_schema='public' and table_name='{t}' order by ordinal_position").split("\n")
        cols = []
        for r in rows:
            name, typ, nul, dflt, ml = r.split("|", 4) if r.count("|") == 4 else (r.split("|")[0], r.split("|")[1], r.split("|")[2], "|".join(r.split("|")[3:-1]), r.split("|")[-1])
            ty = norm_type(typ) + (f"({ml})" if ml else "")
            cols.append({"name": name, "type": ty, "notnull": nul == "NO", "default": None if dflt == "<null>" else norm_default(dflt)})
        pk = psql(db, f"select a.attname from pg_index i join pg_attribute a on a.attrelid=i.indrelid and a.attnum=any(i.indkey) where i.indrelid='public.{t}'::regclass and i.indisprimary order by array_position(i.indkey, a.attnum)").split("\n")
        pk = [p for p in pk if p]
        idx, uniq = [], []
        for line in psql(db, f"select i.relname||'|'||ix.indisunique||'|'||ix.indisprimary||'|'||coalesce((select string_agg(a.attname, ',' order by array_position(ix.indkey::int2[], a.attnum)) from pg_attribute a where a.attrelid=ix.indrelid and a.attnum=any(ix.indkey)),'')||'|'||coalesce(con.contype::text,'') from pg_index ix join pg_class i on i.oid=ix.indexrelid left join pg_constraint con on con.conindid=ix.indexrelid and con.contype in ('u','p') where ix.indrelid='public.{t}'::regclass order by 1").split("\n"):
            if not line: continue
            name, u, p, cs, ct = line.split("|")
            if p == "true": continue
            ent = {"cols": cs.split(","), "origin": "u" if ct == "u" else "c", "name": name}
            (uniq if u == "true" else idx).append(ent)
        fks = []
        for line in psql(db, f"select a.attname||'|'||cf.relname||'.'||af.attname||'|'||c.confdeltype::text||'|'||c.confupdtype::text from pg_constraint c join pg_attribute a on a.attrelid=c.conrelid and a.attnum=c.conkey[1] join pg_class cf on cf.oid=c.confrelid join pg_attribute af on af.attrelid=c.confrelid and af.attnum=c.confkey[1] where c.contype='f' and c.conrelid='public.{t}'::regclass order by 1").split("\n"):
            if not line: continue
            col, ref, d, u = line.split("|")
            m = {"a": "no action", "r": "restrict", "c": "cascade", "n": "set null", "d": "set default"}
            fks.append({"col": col, "ref": ref, "on_delete": m[d], "on_update": m[u]})
        out[t] = {"columns": cols, "pk": pk, "unique": uniq, "indexes": idx, "fks": fks}
    return out


def canon(d):
    out = {}
    for t, v in d.items():
        if t in ("sessions", "migrations"):
            continue
        out[t] = {
            "columns": [(c["name"], "bigint" if c["type"] == "integer" else c["type"], c["notnull"], c["default"]) for c in v["columns"]],
            "pk": v["pk"],
            "unique": sorted(tuple(u["cols"]) for u in v["unique"]),
            "indexes": sorted(tuple(i["cols"]) for i in v["indexes"]),
            "fks": sorted((f["col"], f["ref"], f["on_delete"], f["on_update"]) for f in v["fks"]),
        }
    return out


def main(argv):
    if argv[0] == "--dump":
        d = sqlite_dump(argv[2]) if argv[1] == "sqlite" else pg_dump(argv[2])
        print(json.dumps(d, indent=1, sort_keys=True))
        return 0
    a, b = canon(sqlite_dump(argv[0])), canon(pg_dump(argv[1]))
    diffs = 0
    for t in sorted(set(a) | set(b)):
        if t not in a or t not in b:
            print(f"table {t}: only on {'SQLite' if t in a else 'PostgreSQL'}"); diffs += 1; continue
        for k in a[t]:
            if a[t][k] != b[t][k]:
                print(f"{t}.{k}: SQLite={a[t][k]} PostgreSQL={b[t][k]}"); diffs += 1
    print(f"{len(a)} tables compared, {diffs} differences")
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
