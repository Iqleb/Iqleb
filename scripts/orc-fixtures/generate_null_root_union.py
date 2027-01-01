import argparse
import pathlib

import pyarrow.orc as pyarrow_orc
import pyorc

NULL_ROOT_ROWS = [(1, "a"), None, (3, "c"), None, (5, None), (6, "f")]
UNION_ROWS = [(1, 7), (2, "x"), (3, None), (4, 9), (5, "yz")]


def write(path, schema, rows):
    with open(path, "wb") as handle:
        writer = pyorc.Writer(handle, schema)
        for row in rows:
            writer.write(row)
        writer.close()


def cells(path):
    return [list(row.values()) for row in pyarrow_orc.read_table(path).to_pylist()]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=pathlib.Path)
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    write(out / "null_root_rows.orc", "struct<id:int,name:string>", NULL_ROOT_ROWS)
    write(out / "union_int_string.orc", "struct<id:int,u:uniontype<int,string>>", UNION_ROWS)
    for name in ("null_root_rows", "union_int_string"):
        print(name, cells(out / f"{name}.orc"))


main()
