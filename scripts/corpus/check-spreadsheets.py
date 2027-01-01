import argparse
import datetime as dt
import json
import pathlib
import random
import subprocess
import sys
import tempfile

import openpyxl
import pandas as pd
import xlwt
from openpyxl.utils.datetime import CALENDAR_MAC_1904

CELLS = [
    ("int", 42, None, "42"),
    ("big", 123456789012, None, "123456789012"),
    ("real", 0.1, None, "0.1"),
    ("third", 1 / 3, None, 1 / 3),
    ("percent", 0.125, "0.00%", "0.125"),
    ("money", 1234.5, '"$"#,##0.00', "1234.5"),
    ("negative", -1234.5, '#,##0.00;(#,##0.00)', "-1234.5"),
    ("scientific", 12345.678, "0.00E+00", "12345.678"),
    ("fraction", 0.75, "# ?/?", "0.75"),
    ("padded", 42, "000000", "42"),
    ("day", dt.date(2024, 2, 29), "yyyy-mm-dd", "2024-02-29"),
    ("long day", dt.date(1999, 12, 31), "dddd, mmmm d, yyyy", "1999-12-31"),
    ("moment", dt.datetime(2024, 2, 29, 23, 59, 59), "yyyy-mm-dd hh:mm:ss", "2024-02-29T23:59:59"),
    ("time", dt.time(13, 45, 30), "hh:mm:ss", "13:45:30"),
    ("duration", dt.timedelta(hours=27, minutes=5), "[h]:mm:ss", "27:05:00"),
    ("true", True, None, "true"),
    ("false", False, None, "false"),
    ("division error", "#DIV/0!", None, None),
    ("missing error", "#N/A", None, None),
    ("spaces", " 007 ", None, " 007 "),
    ("digits as text", "007", None, "007"),
    ("two lines", "a\nb", None, "a\nb"),
    ("unicode", "عربي 🙂", None, "عربي 🙂"),
    ("formula", "=B2*2", None, "84"),
    ("text formula", '="x"&"y"', None, "xy"),
    ("date formula", "=DATE(2024,1,15)", "yyyy-mm-dd", "2024-01-15"),
    ("boolean formula", "=1>0", None, "true"),
    ("error formula", "=1/0", None, None),
    ("thousands", 1234567, "#,##0", "1234567"),
]
SHEETS = ["Main", "Hidden", "Merged", "ورقة 2"]
MOMENT_FORMAT = "yyyy-mm-dd hh:mm:ss"
TYPED = {
    "whole": ([0, -5, 123456789012], None),
    "real": ([0.1, -2.5e-10, 1234567.5], None),
    "flag": ([True, False, True], None),
    "day": ([dt.datetime(1900, 3, 1), dt.datetime(2024, 2, 29), dt.datetime(9999, 12, 31)], "yyyy-mm-dd"),
    "at": ([dt.datetime(1969, 12, 31, 23, 59, 59), dt.datetime(2000, 1, 1, 0, 0, 1), dt.datetime(2024, 2, 29, 12, 0)], MOMENT_FORMAT),
}
SERIAL_VALUE = "1995-12-30T23:00:00"


def source_workbook(path):
    book = openpyxl.Workbook()
    main_sheet = book.active
    main_sheet.title = SHEETS[0]
    main_sheet.append(["kind", "value"])
    for name, value, number_format, _ in CELLS:
        main_sheet.append([name, value])
        if number_format:
            main_sheet.cell(main_sheet.max_row, 2).number_format = number_format
    hidden = book.create_sheet(SHEETS[1])
    hidden.append(["a"])
    hidden.append(["secret"])
    hidden.sheet_state = "hidden"
    merged = book.create_sheet(SHEETS[2])
    merged.append(["a", "b", "c"])
    merged.append(["span", None, 1])
    merged.merge_cells("A2:B2")
    merged.append(["x", "y", 2])
    merged.row_dimensions[3].hidden = True
    other = book.create_sheet(SHEETS[3])
    other.append(["Name", "Count"])
    other.append(["n", 1])
    book.save(path)


class Run:
    def __init__(self, binary, work):
        self.binary = binary
        self.work = work
        self.problems = []
        self.checks = 0

    def office(self, source, target):
        expected = self.work / "office" / f"{source.stem}.{target}"
        expected.unlink(missing_ok=True)
        subprocess.run(["soffice", f"-env:UserInstallation={(self.work / 'profile').as_uri()}", "--headless", "--convert-to", target, "--outdir", str(self.work / "office"), str(source)], capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=180)
        return expected

    def convert(self, source, target, *options):
        out = self.work / f"{source.name}.out.{target}"
        out.unlink(missing_ok=True)
        run = subprocess.run([self.binary, "convert", str(source), "--to", target, "-o", str(out), "--overwrite", *options], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
        if run.returncode != 0:
            raise SystemExit(f"{source.name} to {target}: {run.stdout}{run.stderr}")
        return out, run.stderr

    def rows(self, source, *options):
        out, notes = self.convert(source, "jsonl", *options)
        return [json.loads(line, object_pairs_hook=record) for line in out.read_text(encoding="utf-8").splitlines()], notes

    def check(self, label, problems):
        self.checks += 1
        self.problems.extend(f"{label}: {problem}" for problem in problems)
        print(f"{'DIFF' if problems else 'PASS':5} {label}")


def number_or_text(want, got):
    if isinstance(want, float):
        return isinstance(got, str) and abs(float(got) - want) < 1e-14
    return got == want


def iso_duration(text):
    hours, minutes, seconds = text.split(":")
    return f"PT{int(hours)}H{minutes}M{seconds}S"


def cell_problems(rows, kind):
    if len(rows) != len(CELLS):
        return [f"{len(rows)} rows"]
    problems = []
    for (name, _, _, want), row in zip(CELLS, rows):
        if kind == "ods" and name in ("time", "duration"):
            want = iso_duration(want)
        if kind != "xls" and name == "padded":
            want = "000042"
        if list(row) != ["kind", "value"] or row["kind"] != name or not number_or_text(want, row.get("value")):
            problems.append(f"{name} want {want!r} got {row.get('value')!r}")
    return problems


def sheet_problems(path):
    if path.suffix == ".xlsx":
        names = openpyxl.load_workbook(path, read_only=True).sheetnames
    else:
        names = pd.ExcelFile(path, engine="odf").sheet_names
    return [] if names == ["Sheet1"] else [f"sheets {names}"]


def record(pairs):
    row = {}
    for name, value in pairs:
        row[f"{name} again" if name in row else name] = value
    return row


def read_back(path, **options):
    if path.suffix == ".xlsx":
        rows = openpyxl.load_workbook(path, data_only=True).active.iter_rows(values_only=True)
        names = next(rows)
        return [record(zip(names, row)) for row in rows]
    return pd.read_excel(path, engine="odf", dtype=object, **options).to_dict("records")


def written_value(value):
    return None if value == "" else value


def typed_values(rows):
    return [{name: (type(value).__name__, value) for name, value in row.items()} for row in rows]


def workbooks(run):
    source = run.work / "cells.xlsx"
    source_workbook(source)
    files = {"xlsx": run.office(source, "xlsx"), "xls": run.office(source, "xls"), "ods": run.office(source, "ods")}
    for kind, path in files.items():
        rows, notes = run.rows(path)
        problems = cell_problems(rows, kind)
        if "3 other sheets were not converted" not in notes:
            problems.append("no note about the other sheets")
        run.check(f"read {kind} written by LibreOffice", problems)
        for sheet, want in (("Hidden", [{"a": "secret"}]), ("Merged", [{"a": "span", "b": None, "c": 1}, {"a": "x", "b": "y", "c": 2}]), (SHEETS[3], [{"Name": "n", "Count": 1}])):
            got, _ = run.rows(path, "--sheet", sheet)
            run.check(f"read {kind} sheet {sheet}", [] if typed_values(got) == typed_values(want) else [f"got {got!r:.200}"])
        for target in ("xlsx", "ods", "csv"):
            if target == kind:
                continue
            out, _ = run.convert(path, target)
            if target == "csv":
                got, problems = pd.read_csv(out, dtype=str, keep_default_na=False, skip_blank_lines=False).to_dict("records"), []
            else:
                got, problems = read_back(out, keep_default_na=False), sheet_problems(out)
            got = [{name: written_value(value) for name, value in row.items()} for row in got]
            run.check(f"{kind} to {target}", problems + cell_problems(got, kind))


def native(value):
    if isinstance(value, pd.Timestamp):
        value = value.to_pydatetime()
    return type(value).__name__, value


def typed(run):
    book = openpyxl.Workbook()
    sheet = book.active
    sheet.append(list(TYPED))
    for index in range(3):
        sheet.append([values[index] for values, _ in TYPED.values()])
        for column, (_, number_format) in enumerate(TYPED.values(), 1):
            if number_format:
                sheet.cell(sheet.max_row, column).number_format = number_format
    source = run.work / "typed.xlsx"
    book.save(source)
    want = [{name: native(values[index]) for name, (values, _) in TYPED.items()} for index in range(3)]
    for path in (run.office(source, "xlsx"), run.office(source, "xls"), run.office(source, "ods")):
        for target in ("xlsx", "ods"):
            if path.suffix == f".{target}":
                continue
            out, _ = run.convert(path, target)
            got = [[(name, native(value)) for name, value in row.items()] for row in read_back(out)]
            problems = sheet_problems(out) + ([] if got == [list(row.items()) for row in want] else [f"got {got!r:.600}"])
            run.check(f"typed {path.suffix[1:]} to {target}", problems)


def moments(run):
    generator = random.Random(1)
    values = [dt.datetime(1905, 1, 1) + dt.timedelta(seconds=generator.randrange(0, 3_000_000_000)) for _ in range(2000)]
    want = [{"at": value.isoformat()} for value in values]
    for name, epoch in (("y1900", None), ("y1904", CALENDAR_MAC_1904)):
        book = openpyxl.Workbook()
        if epoch:
            book.epoch = epoch
        sheet = book.active
        sheet.append(["at"])
        for value in values:
            sheet.append([value])
            sheet.cell(sheet.max_row, 1).number_format = MOMENT_FORMAT
        path = run.work / f"{name}.xlsx"
        book.save(path)
        for source in (path, run.office(path, "xls")):
            got, _ = run.rows(source)
            bad = [(want_row["at"], row["at"]) for want_row, row in zip(want, got) if want_row != row]
            run.check(f"2000 moments in {source.name}", [] if len(got) == len(want) and not bad else [f"{len(got)} rows, {len(bad)} differ, first {bad[:1]}"])
    book = xlwt.Workbook()
    sheet = book.add_sheet("s")
    style = xlwt.easyxf(num_format_str=MOMENT_FORMAT)
    sheet.write(0, 0, "at")
    for index, value in enumerate(values, 1):
        sheet.write(index, 0, value, style)
    path = run.work / "xlwt.xls"
    book.save(path)
    got, _ = run.rows(path)
    run.check("2000 moments written by xlwt", [] if got == want else [f"{sum(a != b for a, b in zip(got, want))} differ"])


def same_serial(run):
    serial = 35063.95833333334
    book = xlwt.Workbook()
    sheet = book.add_sheet("s")
    sheet.write(0, 0, "at")
    sheet.write(1, 0, serial, xlwt.easyxf(num_format_str=MOMENT_FORMAT))
    old = run.work / "serial.xls"
    book.save(old)
    book = openpyxl.Workbook()
    book.active.append(["at"])
    book.active.append([serial])
    book.active["A2"].number_format = MOMENT_FORMAT
    new = run.work / "serial.xlsx"
    book.save(new)
    got = [run.rows(path)[0][0]["at"] for path in (old, new)]
    run.check(f"serial {serial} in xls and xlsx", [] if got == [SERIAL_VALUE] * 2 else [f"xls and xlsx read {got}"])


def main():
    parser = argparse.ArgumentParser(description="Check spreadsheet conversions against programs that share no code with Iqleb.")
    parser.add_argument("binary")
    parser.add_argument("--keep")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        work = pathlib.Path(args.keep or temporary).resolve()
        work.mkdir(parents=True, exist_ok=True)
        run = Run(str(pathlib.Path(args.binary).resolve()), work)
        print(f"openpyxl {openpyxl.__version__}, xlwt {xlwt.__VERSION__}, pandas {pd.__version__}")
        workbooks(run)
        typed(run)
        moments(run)
        same_serial(run)
    print(f"{run.checks} checks, {len(run.problems)} problems")
    for problem in run.problems:
        print(problem, file=sys.stderr)
    return 1 if run.problems else 0


if __name__ == "__main__":
    sys.exit(main())
