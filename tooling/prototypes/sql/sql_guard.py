"""Guard SQL untuk sandbox: allow-list sqlglot dan allow-list pglast (parser PostgreSQL asli)."""
from __future__ import annotations

import json
import re

import pglast
import sqlglot
from sqlglot import exp

ALLOWED_TABLES = {"t", "u", "lineitem", "orders", "nation", "part", "supplier", "partsupp",
                  "customer", "events", "tenants"}
# fungsi non-bawaan-sqlglot yang boleh (Anonymous); fungsi bawaan sqlglot (Sum, Lower, ...) lolos otomatis
ANON_OK = {"jsonb_typeof", "jsonb_array_length", "jsonb_extract_path_text", "btrim"}
# nama fungsi yang boleh di sisi pglast (tak terkualifikasi, atau pg_catalog.<nama>)
PG_FUNC_OK = {"count", "sum", "avg", "min", "max", "lower", "upper", "extract", "date_part",
              "date_trunc", "substring", "nullif", "abs", "round", "length", "row_number", "rank",
              "dense_rank", "lag", "lead", "btrim", "jsonb_typeof", "jsonb_array_length",
              "jsonb_extract_path_text", "like_escape", "overlay", "position", "timezone", "not_like",
              "ilike", "texticlike", "textlike", "bpchar", "numeric", "float8", "int4", "date", "text",
              "varchar", "timestamp", "timestamptz", "jsonb", "interval"}
MAX_LEN, MAX_RELATIONS, MAX_DEPTH = 20_000, 12, 8
_CTRL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")


def _g(*names):
    return tuple(getattr(exp, n) for n in names if hasattr(exp, n))


BAD_NODES = _g("Insert", "Update", "Delete", "Merge", "Create", "Drop", "Alter", "Command", "Copy",
               "Set", "Into", "Lock", "TruncateTable", "Use", "Transaction", "Commit", "Rollback",
               "Analyze", "Pragma", "Describe", "Grant", "Show", "Kill", "Declare", "LoadData",
               "ExplodingGenerateSeries", "GenerateSeries", "AlterTable")


class Reject(Exception):
    pass


def guard_sqlglot(sql: str) -> None:
    if len(sql) > MAX_LEN or _CTRL.search(sql):
        raise Reject("panjang/karakter kontrol")
    try:
        stmts = sqlglot.parse(sql, read="postgres")
    except Exception as e:  # ParseError, TokenError, dll => fail closed
        raise Reject(f"parse: {type(e).__name__}")
    stmts = [s for s in stmts if s is not None]
    if len(stmts) != 1:
        raise Reject("harus tepat 1 statement")
    root = stmts[0]
    if not isinstance(root, (exp.Select, exp.Union, exp.Subquery)):
        raise Reject(f"akar bukan SELECT: {type(root).__name__}")
    ctes = {c.alias.lower() for c in root.find_all(exp.CTE)}
    n_rel = 0
    for node in root.walk():
        if isinstance(node, BAD_NODES):
            raise Reject(f"node terlarang: {type(node).__name__}")
        if isinstance(node, exp.With) and node.args.get("recursive"):
            raise Reject("WITH RECURSIVE")
        if isinstance(node, exp.Anonymous):
            name = (node.name or "").lower()
            if name not in ANON_OK or isinstance(node.parent, exp.Dot):
                raise Reject(f"fungsi tak diizinkan: {name!r}")
        if isinstance(node, exp.Table):
            n_rel += 1
            if isinstance(node.this, exp.Identifier):
                if node.args.get("db") or node.args.get("catalog"):
                    raise Reject("tabel terkualifikasi schema")
                if node.name.lower() not in ALLOWED_TABLES | ctes:
                    raise Reject(f"tabel tak diizinkan: {node.name}")
            else:
                raise Reject("sumber FROM non-tabel (table function)")
        if isinstance(node, exp.Select) and (node.args.get("locks") or node.args.get("into")):
            raise Reject("FOR UPDATE/INTO")
    if n_rel > MAX_RELATIONS:
        raise Reject("terlalu banyak relasi")


def _walk_json(o):
    if isinstance(o, dict):
        yield o
        for v in o.values():
            yield from _walk_json(v)
    elif isinstance(o, list):
        for v in o:
            yield from _walk_json(v)


def guard_pglast(sql: str) -> None:
    if len(sql) > MAX_LEN or _CTRL.search(sql):
        raise Reject("panjang/karakter kontrol")
    try:
        tree = json.loads(pglast.parser.parse_sql_json(sql))
    except Exception as e:
        raise Reject(f"parse: {type(e).__name__}")
    stmts = tree["stmts"]
    if len(stmts) != 1:
        raise Reject("harus tepat 1 statement")
    root = stmts[0]["stmt"]
    if list(root) != ["SelectStmt"]:
        raise Reject(f"akar bukan SELECT: {list(root)}")
    ctes = {c["CommonTableExpr"]["ctename"].lower() for c in _walk_json(root) if "CommonTableExpr" in c}
    n_rel = 0
    for d in _walk_json(root):
        for k, v in d.items():
            if k in ("intoClause", "lockingClause") and v:
                raise Reject(f"{k}")
            if k == "withClause" and v.get("recursive"):
                raise Reject("WITH RECURSIVE")
            if k == "CommonTableExpr" and list(v["ctequery"]) != ["SelectStmt"]:
                raise Reject("CTE bukan SELECT")
            if k == "RangeFunction":
                raise Reject("table function")
            if k == "FuncCall":
                names = [x["String"]["sval"].lower() for x in v["funcname"]]
                if len(names) > 1 and names[:-1] != ["pg_catalog"]:
                    raise Reject(f"fungsi terkualifikasi: {names}")
                if names[-1] not in PG_FUNC_OK:
                    raise Reject(f"fungsi tak diizinkan: {names[-1]}")
            if k == "RangeVar":
                n_rel += 1
                if v.get("schemaname") not in (None, "public"):
                    raise Reject(f"schema: {v['schemaname']}")
                if v["relname"].lower() not in ALLOWED_TABLES | ctes:
                    raise Reject(f"tabel tak diizinkan: {v['relname']}")
            if k in ("SubLink",) and v.get("subLinkType") is None:
                pass
    if n_rel > MAX_RELATIONS:
        raise Reject("terlalu banyak relasi")


# ---------- CREATE INDEX ----------
INDEX_METHODS = {"btree", "gin", "gist", "brin"}
MAX_INDEXES_PER_TASK, MAX_INDEX_COLS = 3, 4


def guard_index_pglast(stmts_sql: list[str]) -> None:
    if len(stmts_sql) > MAX_INDEXES_PER_TASK:
        raise Reject("terlalu banyak indeks")
    for sql in stmts_sql:
        try:
            tree = json.loads(pglast.parser.parse_sql_json(sql))
        except Exception as e:
            raise Reject(f"parse: {type(e).__name__}")
        if len(tree["stmts"]) != 1 or list(tree["stmts"][0]["stmt"]) != ["IndexStmt"]:
            raise Reject("bukan satu CREATE INDEX")
        ix = tree["stmts"][0]["stmt"]["IndexStmt"]
        if ix.get("concurrent"):
            raise Reject("CONCURRENTLY tak boleh di sandbox (tx)")
        if ix.get("accessMethod", "btree") not in INDEX_METHODS:
            raise Reject(f"metode: {ix.get('accessMethod')}")
        if ix["relation"]["relname"].lower() not in ALLOWED_TABLES:
            raise Reject("tabel tak diizinkan")
        if len(ix["indexParams"]) > MAX_INDEX_COLS:
            raise Reject("terlalu banyak kolom")
        if ix.get("tableSpace") or ix.get("options"):
            raise Reject("tablespace/options tak diizinkan")
        for d in _walk_json(ix):
            if "FuncCall" in d:
                nm = d["FuncCall"]["funcname"][-1]["String"]["sval"].lower()
                if nm not in PG_FUNC_OK:
                    raise Reject(f"fungsi di indeks: {nm}")
