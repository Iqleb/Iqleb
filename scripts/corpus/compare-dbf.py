import csv
import subprocess
import sys

from dbfread import DBF


def cell(value):
    if value is None:
        return ""
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(value)


def same(actual, expected):
    if actual == expected:
        return True
    try:
        return float(actual) == float(expected)
    except ValueError:
        return False


def compare(binary, path, encoding):
    table = DBF(path, encoding=encoding, char_decode_errors="strict", ignore_missing_memofile=True)
    expected = [[cell(row[name]) for name in table.field_names] for row in table]
    out = subprocess.run(
        [binary, "convert", path, "--to", "csv", "--input-encoding", encoding, "--output", "-"],
        capture_output=True, stdin=subprocess.DEVNULL, check=True,
    ).stdout.decode("utf-8")
    rows = list(csv.reader(out.splitlines()))
    header, actual = rows[0], rows[1:]
    problems = []
    if header != table.field_names:
        problems.append(f"header {header} != {table.field_names}")
    if len(actual) != len(expected):
        problems.append(f"{len(actual)} rows != {len(expected)}")
    for index, (a, e) in enumerate(zip(actual, expected)):
        for name, x, y in zip(header, a, e):
            if not same(x, y):
                problems.append(f"row {index + 1} {name}: {x!r} != {y!r}")
    return len(expected), problems


binary, encoding, *paths = sys.argv[1:]
failed = False
for path in paths:
    rows, problems = compare(binary, path, encoding)
    print(f"{path}: {rows} rows, {len(problems)} differences")
    for problem in problems[:10]:
        print("  ", problem)
    failed = failed or bool(problems)
sys.exit(1 if failed else 0)
