from __future__ import annotations

import sqlite3
import tempfile
from pathlib import Path
from typing import Iterator

from . import FAMILIES, Member, derive

TYPES = ("INTEGER", "REAL", "TEXT", "BLOB", "NUMERIC", "")
VIRTUAL = ("fts5", "rtree", "ghost")
SHADOW_SUFFIXES = ("data", "idx", "content", "docsize", "config", "node", "rowid", "parent", "notes", "x")


def value(rng, kind: str):
    if rng.random() < 0.15:
        return None
    if kind == "INTEGER":
        return rng.choice((0, 1, -7, 2**40, 2**62))
    if kind == "REAL":
        return rng.choice((0.5, -2.25, 1e10))
    if kind == "BLOB":
        return bytes(rng.randrange(256) for _ in range(rng.randrange(6)))
    return rng.choice(("a", "b c", "ünï", "42", "x,y"))


def plain_table(rng, conn: sqlite3.Connection, name: str) -> None:
    kinds = [rng.choice(TYPES) for _ in range(rng.randrange(1, 6))]
    columns = [f"c{i} {kind}" for i, kind in enumerate(kinds)]
    suffix = ""
    if rng.random() < 0.2:
        columns[0] = f"c0 {kinds[0]} PRIMARY KEY"
        suffix = " WITHOUT ROWID" if rng.random() < 0.5 else ""
    if rng.random() < 0.2 and suffix == "":
        columns.append(f"g INTEGER GENERATED ALWAYS AS (length(c0)) {rng.choice(('VIRTUAL', 'STORED'))}")
    conn.execute(f'CREATE TABLE "{name}" ({", ".join(columns)}){suffix}')
    rows = {}
    for _ in range(rng.randrange(0, 8)):
        first = value(rng, kinds[0])
        rows[first if suffix else rng.random()] = [first] + [value(rng, k) for k in kinds[1:]]
    for row in rows.values():
        marks = ", ".join("?" for _ in row)
        names = ", ".join(f"c{i}" for i in range(len(row)))
        try:
            conn.execute(f'INSERT INTO "{name}" ({names}) VALUES ({marks})', row)
        except sqlite3.IntegrityError:
            pass


def virtual_table(rng, conn: sqlite3.Connection, name: str, module: str) -> None:
    if module == "fts5":
        conn.execute(f'CREATE VIRTUAL TABLE "{name}" USING fts5(title, body)')
        for _ in range(rng.randrange(0, 4)):
            conn.execute(f'INSERT INTO "{name}" VALUES (?, ?)', (value(rng, "TEXT"), value(rng, "TEXT")))
    elif module == "rtree":
        conn.execute(f'CREATE VIRTUAL TABLE "{name}" USING rtree(id, lo, hi)')
        for i in range(rng.randrange(0, 4)):
            conn.execute(f'INSERT INTO "{name}" VALUES (?, ?, ?)', (i, 0.5 * i, 0.5 * i + 1))
    else:
        conn.execute("PRAGMA writable_schema = ON")
        conn.execute(
            "INSERT INTO sqlite_master VALUES ('table', ?1, ?1, 0, ?2)",
            (name, f'CREATE VIRTUAL TABLE "{name}" USING nosuchmodule()'),
        )
        conn.execute("PRAGMA writable_schema = OFF")


def build(seed: int, index: int, path: Path) -> None:
    rng = derive(seed, "sqlite", index)
    conn = sqlite3.connect(path)
    names: list[str] = []
    for n in range(rng.randrange(1, 6)):
        name = rng.choice(("t", "Data", "my_table", "docs", "x y")) + str(n)
        names.append(name)
        plain_table(rng, conn, name)
    for n in range(rng.randrange(0, 3)):
        name = rng.choice(("docs", "spans", "Docs_Index", "idx")) + f"v{n}"
        virtual_table(rng, conn, name, rng.choice(VIRTUAL))
        names.append(name)
    for name in list(names):
        if rng.random() < 0.4:
            try:
                plain_table(rng, conn, f"{name}_{rng.choice(SHADOW_SUFFIXES)}")
            except sqlite3.OperationalError:
                pass
    for n in range(rng.randrange(0, 5)):
        conn.execute(f'CREATE VIEW "view{n}" AS SELECT * FROM "{rng.choice(names[:1])}"')
    if rng.random() < 0.3:
        conn.execute("CREATE TABLE seq (id INTEGER PRIMARY KEY AUTOINCREMENT, v)")
        conn.execute("INSERT INTO seq (v) VALUES (1)")
    if rng.random() < 0.3:
        conn.execute(f'CREATE INDEX i0 ON "{names[0]}" (c0)')
        conn.execute("ANALYZE")
    if rng.random() < 0.3:
        conn.execute(f'CREATE TRIGGER trg AFTER INSERT ON "{names[0]}" BEGIN SELECT 1; END')
    conn.commit()
    conn.close()


@FAMILIES.register("sqlite")
def sqlite_family(seed: int, count: int) -> Iterator[Member]:
    with tempfile.TemporaryDirectory() as scratch:
        for index in range(count):
            path = Path(scratch) / f"db_{index}.sqlite"
            build(seed, index, path)
            yield f"sqlite_{index:04d}.sqlite", path.read_bytes()
