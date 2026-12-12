"""Prototipe: anonymizer deterministik + de-anonymizer + canonical AST hash (sqlglot, dialek postgres)."""
from __future__ import annotations

import hashlib
import hmac
import re

import sqlglot
from sqlglot import exp

DIALECT = "postgres"
_SIMPLE = re.compile(r"^[a-z_][a-z0-9_]*$")


def _key(ident: exp.Identifier) -> str:
    name = ident.name
    # PG melipat unquoted ke huruf kecil; quoted mixed-case tetap berbeda.
    return name if ident.args.get("quoted") and name != name.lower() else name.lower()


class Anonymizer:
    def __init__(self, salt: bytes, literals: str = "hash"):
        self.salt = salt
        self.literals = literals  # "hash" | "keep"
        self.fwd: dict[str, str] = {}
        self.rev: dict[str, str] = {}
        self.lit_fwd: dict[str, str] = {}
        self.lit_rev: dict[str, str] = {}

    def _token(self, prefix: str, name: str) -> str:
        d = hmac.new(self.salt, f"{prefix}:{name}".encode(), hashlib.sha256).hexdigest()[:8]
        tok = f"{prefix}_{d}"
        assert self.rev.get(tok, name) == name, "tabrakan token"
        return tok

    @staticmethod
    def _roles(tree: exp.Expression) -> dict[str, str]:
        roles: dict[str, str] = {}
        for t in tree.find_all(exp.Table):
            for part in ("this", "db", "catalog"):
                ident = t.args.get(part)
                if isinstance(ident, exp.Identifier):
                    roles.setdefault(_key(ident), "tbl")
        for c in tree.find_all(exp.CTE):
            roles[_key(c.args["alias"].this)] = "tbl"
        for ta in tree.find_all(exp.TableAlias):
            if isinstance(ta.this, exp.Identifier):
                roles.setdefault(_key(ta.this), "als")
        return roles

    def anonymize(self, sql: str) -> str:
        tree = sqlglot.parse_one(sql, read=DIALECT)
        roles = self._roles(tree)
        for node in tree.walk():
            if node.comments:
                node.comments = None
        for ident in list(tree.find_all(exp.Identifier)):
            k = _key(ident)
            if k not in self.fwd:
                tok = self._token(roles.get(k, "col"), k)
                self.fwd[k], self.rev[tok] = tok, k
            ident.set("this", self.fwd[k])
            ident.set("quoted", False)
        if self.literals == "hash":
            for lit in list(tree.find_all(exp.Literal)):
                if lit.is_string and not _typed_context(lit):
                    lit.set("this", self._lit(lit.this))
        return tree.sql(dialect=DIALECT, comments=False)

    def _lit(self, s: str) -> str:
        # pertahankan wildcard LIKE (% dan _) dan panjang kasar; isi diganti token HMAC
        core = s.strip("%")
        pre, post = "%" * (len(s) - len(s.lstrip("%"))), "%" * (len(s) - len(s.rstrip("%")))
        d = hmac.new(self.salt, f"lit:{core}".encode(), hashlib.sha256).hexdigest()[: max(4, min(len(core), 16))]
        tok = f"{pre}{d}{post}"
        self.lit_fwd[s], self.lit_rev[tok] = tok, s
        return tok

    def deanonymize(self, sql: str) -> str:
        tree = sqlglot.parse_one(sql, read=DIALECT)
        for ident in list(tree.find_all(exp.Identifier)):
            orig = self.rev.get(ident.name)
            if orig is not None:  # identifier baru buatan miner dibiarkan
                ident.set("this", orig)
                ident.set("quoted", not _SIMPLE.match(orig))
        for lit in list(tree.find_all(exp.Literal)):
            if lit.is_string and lit.this in self.lit_rev:
                lit.set("this", self.lit_rev[lit.this])
        return tree.sql(dialect=DIALECT, comments=False)


_TEXT_TYPES = {exp.DataType.Type.TEXT, exp.DataType.Type.VARCHAR, exp.DataType.Type.CHAR}


def _typed_context(lit: exp.Literal) -> bool:
    p = lit.parent
    while isinstance(p, exp.Paren):
        p = p.parent
    if isinstance(p, (exp.Cast, exp.TryCast)):
        return p.to.this not in _TEXT_TYPES  # 'x'::jsonb, DATE '...', interval, uuid, dst.
    return isinstance(p, (exp.Interval, exp.JSONPath, exp.JSONPathKey))


# ---------- canonical AST hash ----------
def _erase(node: exp.Expression) -> str:
    c = node.copy()
    for i in c.find_all(exp.Identifier):
        pass
    for ta in c.find_all(exp.TableAlias):
        ta.set("this", exp.to_identifier("_"))
    for cte in c.find_all(exp.CTE):
        cte.args["alias"].set("this", exp.to_identifier("_"))
    for col in c.find_all(exp.Column):
        if col.args.get("table"):
            col.set("table", exp.to_identifier("_"))
    return c.sql(dialect=DIALECT, comments=False)


def canonical(sql: str, ignore_output_aliases: bool = True) -> str:
    tree = sqlglot.parse_one(sql, read=DIALECT)
    for n in tree.walk():
        n.comments = None
    for ident in tree.find_all(exp.Identifier):
        if not ident.args.get("quoted") or ident.name == ident.name.lower():
            ident.set("this", ident.name.lower())
            ident.set("quoted", False)
    # 2) beri alias eksplisit pada tabel tanpa alias, lalu alpha-rename (DFS, urutan kemunculan)
    from sqlglot.optimizer.qualify_tables import qualify_tables
    tree = qualify_tables(tree, dialect=DIALECT)
    ren: dict[str, str] = {}
    for node in tree.walk(bfs=False):
        if isinstance(node, exp.TableAlias) and isinstance(node.this, exp.Identifier):
            ren.setdefault(node.this.name, f"a{len(ren)}")
    for node in tree.walk(bfs=False):
        if isinstance(node, exp.TableAlias) and isinstance(node.this, exp.Identifier):
            node.this.set("this", ren[node.this.name])
        elif isinstance(node, exp.Table) and not node.args.get("db") and node.name in ren \
                and isinstance(node.this, exp.Identifier):
            node.this.set("this", ren[node.name])
        elif isinstance(node, exp.Column) and isinstance(node.args.get("table"), exp.Identifier) \
                and node.args["table"].name in ren:
            node.args["table"].set("this", ren[node.args["table"].name])
    # 3) urutkan operan komutatif setelah nama kanonik (kunci bebas-seri)
    for eq in list(tree.find_all(exp.EQ)):
        if eq.this.sql(DIALECT) > eq.expression.sql(DIALECT):
            l, r = eq.this.copy(), eq.expression.copy()
            eq.set("this", r)
            eq.set("expression", l)
    for cls in (exp.And, exp.Or):
        for conn in list(tree.find_all(cls)):
            if isinstance(conn.parent, cls):
                continue
            parts = sorted(conn.flatten(), key=lambda p: p.sql(DIALECT))
            new = parts[0].copy()
            for p in parts[1:]:
                new = cls(this=new, expression=p.copy())
            conn.replace(new)
    return tree.sql(dialect=DIALECT, comments=False, normalize=False)


def _sort_eq(p: exp.Expression) -> exp.Expression:
    if isinstance(p, exp.EQ):
        a, b = p.this, p.expression
        if _erase(a) > _erase(b):
            return exp.EQ(this=b.copy(), expression=a.copy())
    return p


def ast_hash(sql: str) -> str:
    return hashlib.sha256(canonical(sql).encode()).hexdigest()[:16]
