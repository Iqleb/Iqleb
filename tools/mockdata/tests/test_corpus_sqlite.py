import sqlite3

from mockdata.corpus import write_corpus


def test_the_families_cover_every_virtual_module_and_a_shadow_name_collision(tmp_path):
    write_corpus("sqlite", 1, 60, tmp_path)
    schemas = []
    for path in tmp_path.iterdir():
        schemas.append([row[0] or "" for row in sqlite3.connect(path).execute("SELECT sql FROM sqlite_master")])
    text = " ".join(" ".join(schema) for schema in schemas)
    assert "fts5" in text and "rtree" in text and "nosuchmodule" in text
    assert "WITHOUT ROWID" in text and "GENERATED" in text and "CREATE VIEW" in text
