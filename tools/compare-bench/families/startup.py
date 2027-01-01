import csv
import json

from harness import Case

from .common import DUCKDB, MAGICK, VIPS, command, common_versions, filee, generate, iqleb, python, rustyfiles
from .images import compared


def table(target):
    with open(target, "w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(["id", "city", "amount"])
        writer.writerows([index, "Vienna", index * 1.5] for index in range(1, 11))


def icon(target):
    from PIL import Image

    Image.radial_gradient("L").resize((64, 64)).convert("RGB").save(target)


def check_rows(path):
    records = json.loads(path.read_text(encoding="utf-8-sig"))
    if len(records) != 10:
        raise ValueError(f"{len(records)} records, expected 10")
    return "10 records"


def cases(corpus, paths):
    tiny = generate(corpus / "tiny.csv", table)
    small = generate(corpus / "tiny.png", icon)

    def line(code):
        return python(paths, "import sys\n" + code, "json")

    return [
        Case("tiny_csv_to_json", "startup", "Start-up cost: 10-row CSV to JSON", [tiny], {
            "iqleb": iqleb(paths, "json"),
            "duckdb": command("json", lambda s, o: [DUCKDB, "-no-agent", "-c",
                f"COPY (FROM read_csv('{s}')) TO '{o}' (FORMAT json, ARRAY true);"]),
            "polars": line("import polars; polars.read_csv(sys.argv[1]).write_json(sys.argv[2])"),
            "pandas": line("import pandas; pandas.read_csv(sys.argv[1]).to_json(sys.argv[2], orient='records')"),
            "miller": command("json", lambda s, o: ["/usr/local/bin/mlr", "--icsv", "--ojson", "cat", s], stdout=True),
            "filee": filee(paths, "json"),
            "rustyfiles": rustyfiles(paths, "json"),
        }, check_rows),
        Case("tiny_png_to_jpg", "startup", "Start-up cost: 64x64 PNG to JPEG", [small], {
            "iqleb": iqleb(paths, "jpg"),
            "imagemagick": command("jpg", lambda s, o: [MAGICK, s, "-quality", "90", o]),
            "libvips": command("jpg", lambda s, o: [VIPS, "copy", s, f"{o}[Q=90]"]),
            "pillow": command("jpg", lambda s, o: ["/opt/bench/img-venv/bin/python", "-I", "-c",
                "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[2], quality=90, subsampling=0)", s, o]),
            "filee": filee(paths, "jpg"),
            "rustyfiles": rustyfiles(paths, "jpg"),
        }, compared(small)),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "duckdb", "polars", "pandas", "miller", "imagemagick", "libvips",
                                   "pillow", "filee", "rustyfiles"])
