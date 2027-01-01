import csv, datetime as dt, glob, json, os, shutil, subprocess, sys
import pyarrow as pa, pyarrow.parquet as pq, pyarrow.ipc as ipc, openpyxl

IQ, W = sys.argv[1], sys.argv[2]
OUT = f"{W}/out"
LOHOME = f"file://{W}/lohome"
shutil.rmtree(OUT, ignore_errors=True)
os.makedirs(OUT)
rows = []
PAV = glob.glob(f"{W}/pyarrow-*.parquet")[0][: -len(".parquet")]
PQ = f"{PAV}.parquet"


def run(args):
    p = subprocess.run([IQ, *args], stdin=subprocess.DEVNULL, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr).strip()


def soffice_csv(path, sheet):
    d = f"{OUT}/lo-{os.path.basename(path)}-{sheet}"
    os.makedirs(d, exist_ok=True)
    flt = f"csv:Text - txt - csv (StarCalc):44,34,76,1,,0,true,true,false,false,false,{sheet}"
    subprocess.run(["soffice", f"-env:UserInstallation={LOHOME}", "--headless", "--convert-to", flt, "--outdir", d, path],
                   stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
    f = glob.glob(f"{d}/*.csv")
    return list(csv.reader(open(f[0], encoding="utf-8", newline=""))) if f else None


def pa_read(path):
    if path.endswith(".parquet"):
        return pq.read_table(path)
    with pa.memory_map(path) as m:
        try:
            return ipc.open_file(m).read_all()
        except pa.ArrowInvalid:
            m.seek(0)
            return ipc.open_stream(m).read_all()


def check(cid, what, cmd, fn):
    code, msg = run(cmd)
    try:
        ok, proof = fn(code, msg)
    except Exception as e:
        ok, proof = False, f"checker error {type(e).__name__}: {e}"
    rows.append((cid, what, "PASS" if ok else "FAIL", "iqleb " + " ".join(cmd), proof))


def cols(t):
    return {n: t.column(n).to_pylist() for n in t.column_names}


def types(t):
    return [str(f.type) for f in t.schema]


LO_SUMMARY = {
    "id_text": ["00123", "007", "0"],
    "name": ["علي أحمد", "Zoë ☃ 日本", None],
    "count": [123456789012, -42, 0],
    "ratio": [1.5, 0.07, None],
    "flag": [True, False, True],
    "day": [dt.date(2024, 1, 15), dt.date(2024, 2, 29), None],
    "stamp": [dt.datetime(2024, 1, 15, 10, 30, 5), dt.datetime(1999, 12, 31, 23, 59, 59), None],
    "note": ['line1\nline2, "quoted"', "plain", None],
    "amount": [12.5, 0.07, None],
    "empty_col": [None, None, None],
}
LO_SUMMARY_CSV = [
    list(LO_SUMMARY),
    ["00123", "علي أحمد", "123456789012", "1.5", "true", "2024-01-15", "2024-01-15T10:30:05", 'line1\nline2, "quoted"', "12.5", ""],
    ["007", "Zoë ☃ 日本", "-42", "0.07", "false", "2024-02-29", "1999-12-31T23:59:59", "plain", "0.07", ""],
    ["0", "", "0", "", "true", "", "", "", "", ""],
]


def eq_summary(t):
    got = cols(t)
    bad = {k: got.get(k) for k in LO_SUMMARY if got.get(k) != LO_SUMMARY[k]}
    return (list(got) == list(LO_SUMMARY) and not bad), f"rows={t.num_rows} types={types(t)}" + (f" MISMATCH={bad}" if bad else "")


def read_csv(p):
    return list(csv.reader(open(p, encoding="utf-8", newline="")))


for kind in ("xlsx", "ods"):
    src = f"{W}/book.{kind}"
    k = kind.upper()
    check(f"L-{k}-1", f"LibreOffice {k} --sheet Summary -> Parquet, read by pyarrow",
          ["convert", src, "--sheet", "Summary", "--to", "parquet", "-o", f"{OUT}/lo-{kind}-summary.parquet", "--overwrite"],
          lambda c, m, kind=kind: (c == 0 and eq_summary(pq.read_table(f"{OUT}/lo-{kind}-summary.parquet"))[0],
                                   eq_summary(pq.read_table(f"{OUT}/lo-{kind}-summary.parquet"))[1] if c == 0 else f"exit {c}: {m}"))
    check(f"L-{k}-2", f"LibreOffice {k} --sheet Summary -> CSV, read by Python csv",
          ["convert", src, "--sheet", "Summary", "--to", "csv", "-o", f"{OUT}/lo-{kind}-summary.csv", "--overwrite"],
          lambda c, m, kind=kind: (c == 0 and read_csv(f"{OUT}/lo-{kind}-summary.csv") == LO_SUMMARY_CSV,
                                   f"rows={read_csv(f'{OUT}/lo-{kind}-summary.csv')}" if c == 0 else f"exit {c}: {m}"))
    check(f"L-{k}-3", f"LibreOffice {k} default (first visible) sheet -> Parquet",
          ["convert", src, "--to", "parquet", "-o", f"{OUT}/lo-{kind}-default.parquet", "--overwrite"],
          lambda c, m, kind=kind: (c == 0 and pq.read_table(f"{OUT}/lo-{kind}-default.parquet").column_names == list(LO_SUMMARY),
                                   f"cols={pq.read_table(f'{OUT}/lo-{kind}-default.parquet').column_names} (hidden Lookup is sheet 0)" if c == 0 else f"exit {c}: {m}"))
    check(f"L-{k}-4", f"LibreOffice {k} --sheet all -> Parquet per sheet",
          ["convert", src, "--sheet", "all", "--to", "parquet", "--output-dir", f"{OUT}/lo-{kind}-all", "--overwrite"],
          lambda c, m, kind=kind: (c == 0 and sorted(os.listdir(f"{OUT}/lo-{kind}-all")) == ["book-Lookup.parquet", "book-Second.parquet", "book-Summary.parquet"]
                                   and cols(pq.read_table(f"{OUT}/lo-{kind}-all/book-Second.parquet")) == {"x": [1, 2], "y": ["one", "two"]}
                                   and eq_summary(pq.read_table(f"{OUT}/lo-{kind}-all/book-Summary.parquet"))[0],
                                   f"files={sorted(os.listdir(f'{OUT}/lo-{kind}-all'))} second={cols(pq.read_table(f'{OUT}/lo-{kind}-all/book-Second.parquet'))}" if c == 0 else f"exit {c}: {m}"))
    check(f"L-{k}-5", f"inspect --list-sheets on LibreOffice {k}",
          ["inspect", src, "--list-sheets"],
          lambda c, m: (c == 0 and "Lookup" in m and "hidden" in m and "Summary" in m and "Second" in m, m.replace("\n", "; ")))

check("L-CSV-1", "LibreOffice-written CSV --all-strings -> Parquet",
      ["convert", f"{W}/book-Summary.csv", "--all-strings", "--to", "parquet", "-o", f"{OUT}/lo-csv.parquet", "--overwrite"],
      lambda c, m: (c == 0 and set(types(pq.read_table(f"{OUT}/lo-csv.parquet"))) == {"string"}
                    and cols(pq.read_table(f"{OUT}/lo-csv.parquet"))["id_text"] == ["00123", "007", "0"]
                    and cols(pq.read_table(f"{OUT}/lo-csv.parquet"))["note"][0] == 'line1\nline2, "quoted"'
                    and cols(pq.read_table(f"{OUT}/lo-csv.parquet"))["count"] == ["123456789012", "-42", "0"],
                    f"types={set(types(pq.read_table(f'{OUT}/lo-csv.parquet')))} {{id_text, count, flag, stamp}}={[cols(pq.read_table(f'{OUT}/lo-csv.parquet'))[k] for k in ('id_text', 'count', 'flag', 'stamp')]}" if c == 0 else f"exit {c}: {m}"))

for kind in ("xlsx", "ods"):
    k = kind.upper()
    o = f"{OUT}/iq-summary.{kind}"

    def lo_read(c, m, o=o):
        if c != 0:
            return False, f"exit {c}: {m}"
        got = soffice_csv(o, 1)
        exp = [r[:] for r in LO_SUMMARY_CSV]
        for r in exp[1:]:
            r[4] = r[4].upper()
            r[6] = r[6].replace("T", " ")
        return got == exp, f"soffice rows={got}"
    check(f"W-{k}-1", f"Parquet (from LO XLSX) -> {k}, read back by LibreOffice --convert-to csv",
          ["convert", f"{OUT}/lo-xlsx-summary.parquet", "--to", kind, "-o", o, "--overwrite"], lo_read)

PA = {
    "id": [1, 2, 3],
    "big": [9007199254740993, -9223372036854775808, None],
    "txt": ["00123", "", "علي"],
    "dec": ["12.50", "0.07", None],
    "ts": ["2024-01-15T10:30:05.123456", None, "1969-12-31T23:59:59"],
    "day": ["2024-01-01", "2024-02-29", None],
    "f": [1.5, None, -0.25],
    "flag": [True, None, False],
    "cat": ["a", "b", "a"],
}


def jsonl_ok(c, m, p):
    if c != 0:
        return False, f"exit {c}: {m}"
    recs = [json.loads(l) for l in open(p, encoding="utf-8")]
    got = {k: [r.get(k) for r in recs] for k in PA}
    bad = {k: got[k] for k in PA if got[k] != PA[k]}
    return not bad and list(recs[0]) == list(PA), f"rows={len(recs)}" + (f" MISMATCH={bad}" if bad else " all 9 columns equal")


check("P-PQ-1", "pyarrow Parquet -> JSONL, read by Python json",
      ["convert", PQ, "--to", "jsonl", "-o", f"{OUT}/pa.jsonl", "--overwrite"],
      lambda c, m: jsonl_ok(c, m, f"{OUT}/pa.jsonl"))
check("P-PQ-2", "pyarrow Parquet -> CSV keeps int64 above 2^53 exact",
      ["convert", PQ, "--to", "csv", "-o", f"{OUT}/pa.csv", "--overwrite"],
      lambda c, m: (c == 0 and read_csv(f"{OUT}/pa.csv")[1][:4] == ["1", "9007199254740993", "00123", "12.50"]
                    and read_csv(f"{OUT}/pa.csv")[2][1] == "-9223372036854775808",
                    f"rows={read_csv(f'{OUT}/pa.csv')}" if c == 0 else f"exit {c}: {m}"))


def pa_xlsx(c, m):
    if c != 0:
        return False, f"exit {c}: {m}"
    got = soffice_csv(f"{OUT}/pa.xlsx", 1)
    ox = list(openpyxl.load_workbook(f"{OUT}/pa.xlsx").active.iter_rows(values_only=True))
    big = ["9007199254740993", "-9223372036854775808"]
    ok = (got[0] == list(PA) and len(got) == 4 and [r[2] for r in got[1:]] == ["00123", "", "علي"]
          and [r[1] for r in ox[1:]] == [*big, None] and [r[1] for r in got[1:]] == [*big, ""]
          and [r[3] for r in got[1:]] == ["12.5", "0.07", ""] and "Wrote 2 values as text in 'big' (2) so every digit is kept" in m and "Wrote 1 empty string as empty cells in 'txt'" in m)
    return ok, f"LibreOffice big={[r[1] for r in got[1:]]} txt={[r[2] for r in got[1:]]} dec={[r[3] for r in got[1:]]}; openpyxl big={[r[1] for r in ox[1:]]}; notes={[l for l in m.splitlines() if l.startswith("note:")]}"


check("P-PQ-3", "pyarrow Parquet -> XLSX, read by LibreOffice and openpyxl",
      ["convert", PQ, "--to", "xlsx", "-o", f"{OUT}/pa.xlsx", "--overwrite"], pa_xlsx)

for name in (".arrow", "-lz4.feather", "-zstd.feather"):
    o = f"{OUT}/{name}.parquet"

    def arrow_ok(c, m, o=o):
        if c != 0:
            return False, f"exit {c}: {m}"
        t = pq.read_table(o)
        g = cols(t)
        exp = dict(PA, ts=[dt.datetime(2024, 1, 15, 10, 30, 5, 123456), None, dt.datetime(1969, 12, 31, 23, 59, 59)],
                   day=[dt.date(2024, 1, 1), dt.date(2024, 2, 29), None])
        bad = {k: g.get(k) for k in exp if g.get(k) != exp[k]}
        return not bad and t.column_names == list(PA), f"types={types(t)}" + (f" MISMATCH={bad}" if bad else "")
    check(f"P{name}", f"pyarrow{name} -> Parquet, read by pyarrow",
          ["convert", f"{PAV}{name}", "--to", "parquet", "-o", o, "--overwrite"], arrow_ok)


shutil.copy(f"{PAV}.arrows", f"{OUT}/stream.arrow")
check("P-stream", "pyarrow Arrow IPC stream saved as .arrow -> refused (documented: file format only)",
      ["convert", f"{OUT}/stream.arrow", "--to", "parquet", "-o", f"{OUT}/stream.parquet", "--overwrite"],
      lambda c, m: (c == 1 and "it is an Arrow IPC stream" in m and not os.path.exists(f"{OUT}/stream.parquet"), f"exit {c}: {m.split(': ', 1)[-1]}"))


def to_arrow_ok(c, m):
    if c != 0:
        return False, f"exit {c}: {m}"
    t = pa_read(f"{OUT}/pa-out.arrow")
    g = cols(t)
    return (t.column_names == list(PA) and g["big"] == PA["big"] and g["txt"] == PA["txt"] and g["f"] == PA["f"]
            and g["flag"] == PA["flag"]), f"types={types(t)} big={g['big']}"


check("P-PQ-4", "pyarrow Parquet -> Arrow IPC, read by pyarrow",
      ["convert", PQ, "--to", "arrow", "-o", f"{OUT}/pa-out.arrow", "--overwrite"], to_arrow_ok)

T_SUMMARY_CSV = [
    ["id_text", "name", "count", "ratio", "flag", "day", "stamp", "note", "empty_col"],
    ["00123", "علي أحمد", "12", "1.5", "true", "2024-01-15", "2024-01-15T10:30:05", 'line1\nline2, "quoted"', ""],
    ["007", "Zoë ☃ 日本", "-3", "0.25", "false", "2023-12-31", "2023-12-31T23:59:59", "plain", ""],
    ["0", "", "0", "0.0", "true", "2024-02-29", "2024-02-29T00:00:00", "", ""],
]
check("T01", "openpyxl XLSX --sheet Summary -> Parquet",
      ["convert", f"{W}/openpyxl-book.xlsx", "--sheet", "Summary", "--to", "parquet", "-o", f"{OUT}/t01.parquet", "--overwrite"],
      lambda c, m: (c == 0 and cols(pq.read_table(f"{OUT}/t01.parquet"))["id_text"] == ["00123", "007", "0"]
                    and types(pq.read_table(f"{OUT}/t01.parquet")) == ["string", "string", "int64", "double", "bool", "date32[day]", "timestamp[us]", "string", "string"],
                    f"types={types(pq.read_table(f'{OUT}/t01.parquet'))}" if c == 0 else f"exit {c}: {m}"))
check("T02", "openpyxl XLSX --sheet Summary -> CSV",
      ["convert", f"{W}/openpyxl-book.xlsx", "--sheet", "Summary", "--to", "csv", "-o", f"{OUT}/t02.csv", "--overwrite"],
      lambda c, m: (c == 0 and read_csv(f"{OUT}/t02.csv") == T_SUMMARY_CSV, f"rows={read_csv(f'{OUT}/t02.csv')}" if c == 0 else f"exit {c}: {m}"))
check("T03", "openpyxl XLSX default visible sheet -> Parquet",
      ["convert", f"{W}/openpyxl-book.xlsx", "--to", "parquet", "-o", f"{OUT}/t03.parquet", "--overwrite"],
      lambda c, m: (c == 0 and pq.read_table(f"{OUT}/t03.parquet").column_names == T_SUMMARY_CSV[0], f"cols={pq.read_table(f'{OUT}/t03.parquet').column_names}" if c == 0 else f"exit {c}: {m}"))
check("T04", "openpyxl XLSX --sheet all -> Parquet",
      ["convert", f"{W}/openpyxl-book.xlsx", "--sheet", "all", "--to", "parquet", "--output-dir", f"{OUT}/t04", "--overwrite"],
      lambda c, m: (c == 0 and sorted(os.listdir(f"{OUT}/t04")) == ["openpyxl-book-Lookup.parquet", "openpyxl-book-Second.parquet", "openpyxl-book-Summary.parquet"]
                    and cols(pq.read_table(f"{OUT}/t04/openpyxl-book-Second.parquet")) == {"x": [1, 2], "y": ["one", "two"]},
                    f"files={sorted(os.listdir(f'{OUT}/t04'))}" if c == 0 else f"exit {c}: {m}"))
check("T05", "CSV --all-strings -> Parquet keeps leading zeros",
      ["convert", f"{W}/text_ids.csv", "--all-strings", "--to", "parquet", "-o", f"{OUT}/t05.parquet", "--overwrite"],
      lambda c, m: (c == 0 and cols(pq.read_table(f"{OUT}/t05.parquet")) == {"zip": ["02134", "10001", "00501"], "sku": ["000042", "000007", "1"], "qty": ["5", "6", None], "note": ["a", 'b,"c"', "d\ne"]},
                    f"{cols(pq.read_table(f'{OUT}/t05.parquet'))}" if c == 0 else f"exit {c}: {m}"))
check("T06", "pyarrow Parquet -> JSONL (= P-PQ-1 on the T fixture shape)",
      ["convert", PQ, "--to", "jsonl", "-o", f"{OUT}/t06.jsonl", "--overwrite"],
      lambda c, m: jsonl_ok(c, m, f"{OUT}/t06.jsonl"))
check("T07", "pyarrow Parquet -> XLSX, read by openpyxl",
      ["convert", PQ, "--to", "xlsx", "-o", f"{OUT}/t07.xlsx", "--overwrite"],
      lambda c, m: (c == 0 and [r[2] for r in list(openpyxl.load_workbook(f"{OUT}/t07.xlsx").active.iter_rows(values_only=True))[1:]] == ["00123", None, "علي"],
                    f"txt={[r[2] for r in list(openpyxl.load_workbook(f'{OUT}/t07.xlsx').active.iter_rows(values_only=True))[1:]]} (empty string written as an empty cell)" if c == 0 else f"exit {c}: {m}"))
check("T08", "pyarrow Arrow -> Parquet, decimal projects to text",
      ["convert", f"{PAV}.arrow", "--to", "parquet", "-o", f"{OUT}/t08.parquet", "--overwrite"],
      lambda c, m: (c == 0 and cols(pq.read_table(f"{OUT}/t08.parquet"))["dec"] == ["12.50", "0.07", None], f"dec={cols(pq.read_table(f'{OUT}/t08.parquet'))['dec']} msg={m!r}" if c == 0 else f"exit {c}: {m}"))
check("T10", "inspect --list-sheets on openpyxl XLSX",
      ["inspect", f"{W}/openpyxl-book.xlsx", "--list-sheets"],
      lambda c, m: (c == 0 and "hidden" in m and "Second" in m, m.replace("\n", "; ")))
check("T11", "pyarrow Parquet -> CSV exact int64",
      ["convert", PQ, "--to", "csv", "-o", f"{OUT}/t11.csv", "--overwrite"],
      lambda c, m: (c == 0 and read_csv(f"{OUT}/t11.csv")[1][1] == "9007199254740993", f"row1={read_csv(f'{OUT}/t11.csv')[1]}" if c == 0 else f"exit {c}: {m}"))

for r in rows:
    print("\t".join(r))
print(f"SUMMARY pass={sum(r[2] == 'PASS' for r in rows)} fail={sum(r[2] == 'FAIL' for r in rows)}")
