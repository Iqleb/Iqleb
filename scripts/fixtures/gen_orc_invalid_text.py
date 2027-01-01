import sys

import pyorc

MARKER = "QQQQQQQQ"
OUT = sys.argv[1]
NESTED = "struct<id:int,tags:array<string>,person:struct<age:int,name:string>,pairs:map<string,string>>"


def write(name, schema, rows, dictionary):
    with open(f"{OUT}/{name}.orc", "wb") as handle:
        writer = pyorc.Writer(
            handle,
            schema,
            compression=pyorc.CompressionKind.NONE,
            row_index_stride=0,
            bloom_filter_columns=[],
            dict_key_size_threshold=dictionary,
        )
        for row in rows:
            writer.write(row)
        writer.close()


names = ["alpha", "beta", "gamma", "delta"]
write(
    "dictionary",
    "struct<id:int,name:string>",
    [(i, MARKER if i == 3 else names[i % 4]) for i in range(12)],
    1.0,
)
write(
    "varchar",
    "struct<id:int,v:varchar(8)>",
    [(i, MARKER if i == 2 else "ok") for i in range(6)],
    0.0,
)
write(
    "char",
    "struct<id:int,c:char(8)>",
    [(i, MARKER if i == 2 else "okokokok") for i in range(6)],
    0.0,
)
for spot in ["list", "struct", "key", "value"]:

    def text(kind):
        return MARKER if kind == spot else "ok"

    row = (1, ["a", text("list")], (7, text("struct")), {text("key"): text("value")})
    write(f"nested_{spot}", NESTED, [row], 0.0)
