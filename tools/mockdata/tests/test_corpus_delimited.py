import csv
import io
import json

import pytest

from mockdata.corpus import write_corpus
from mockdata.corpus.delimited import (
    HUGE_ROW,
    HUGE_WIDTHS,
    LATE_ROWS,
    LATE_WIDTHS,
    WRAPPER_CLASSES,
    WRAPPER_PLACES,
    late_type_name,
    wrapper_name,
)

NAMED_BEFORE_HUGE = len(LATE_ROWS) * len(LATE_WIDTHS) + len(WRAPPER_CLASSES) * len(WRAPPER_PLACES)


def test_another_seed_changes_the_named_cases_alone(tmp_path):
    assert write_corpus("delimited", 1, 5, tmp_path / "a") != write_corpus("delimited", 2, 5, tmp_path / "b")


def test_count_is_the_number_of_files(tmp_path):
    for count in (1, 45, 120):
        out = tmp_path / str(count)
        write_corpus("delimited", 3, count, out)
        assert len([p for p in out.iterdir() if p.is_file()]) == count


@pytest.mark.parametrize("seed", range(1, 8))
def test_late_type_failures_sit_at_the_named_rows(tmp_path, seed):
    write_corpus("delimited", seed, len(LATE_ROWS) * len(LATE_WIDTHS), tmp_path)
    for row in LATE_ROWS:
        for width in LATE_WIDTHS:
            lines = (tmp_path / late_type_name(row, width)).read_text().split("\n")
            assert lines[0].split(",") == [f"c{c}" for c in range(width)]
            rejected = [
                number
                for number, line in enumerate(lines[1:-1], start=1)
                if any(not cell.lstrip("-").isdigit() for cell in line.split(","))
            ]
            assert rejected == [row]
            assert len(lines) - 2 == row + 3


def test_late_type_failures_cover_a_million_rows(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE + len(HUGE_WIDTHS), tmp_path)
    for width in HUGE_WIDTHS:
        lines = (tmp_path / late_type_name(HUGE_ROW, width)).read_text().split("\n")
        assert len(lines) == HUGE_ROW + 3 + 2
        assert any(not cell.lstrip("-").isdigit() for cell in lines[HUGE_ROW].split(","))
        assert all(cell.lstrip("-").isdigit() for cell in lines[HUGE_ROW - 1].split(","))


def test_every_wrapper_class_is_written_at_every_place(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE, tmp_path)
    for kind in WRAPPER_CLASSES:
        for place in WRAPPER_PLACES:
            assert (tmp_path / wrapper_name(kind, place)).is_file()


def test_only_valid_and_duplicate_key_wrappers_parse(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE, tmp_path)
    parsed = set()
    for kind in WRAPPER_CLASSES:
        for place in WRAPPER_PLACES:
            try:
                json.loads((tmp_path / wrapper_name(kind, place)).read_bytes())
            except ValueError:
                continue
            parsed.add(kind)
    assert parsed == {"valid", "dupkey"}


def wrapper_lines(tmp_path, kind, place):
    return (tmp_path / wrapper_name(kind, place)).read_text().split("\n")


@pytest.mark.parametrize("place,member", [("start", 0), ("middle", 4), ("end", 8)])
def test_each_wrapper_class_breaks_exactly_the_member_at_its_place(tmp_path, place, member):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE, tmp_path)
    key = f'"k{member}"'
    at = member + 1
    colon = wrapper_lines(tmp_path, "colon", place)
    assert colon[at].startswith(f"{key} ") and not colon[at].startswith(f"{key}:")
    assert sum(1 for line in colon if line.startswith('"k') and not line.split(" ", 1)[0].endswith(":")) == 1
    strkey = wrapper_lines(tmp_path, "strkey", place)
    assert strkey[at].split(":", 1)[0].isdigit()
    value = wrapper_lines(tmp_path, "value", place)
    assert value[at].removesuffix(",").strip() == f"{key}:"
    badkey = wrapper_lines(tmp_path, "badkey", place)
    assert badkey[at].startswith(f'"k{member}\\q":')
    dupkey = wrapper_lines(tmp_path, "dupkey", place)
    assert dupkey[at].removesuffix(",") == dupkey[at + 1].removesuffix(",")
    missing = wrapper_lines(tmp_path, "missingcomma", place)
    assert not missing[at].endswith(",") and missing[at].startswith(key)
    assert all(line.endswith(",") for j, line in enumerate(missing[1:9], start=1) if j != at)
    trailing = wrapper_lines(tmp_path, "trailingcomma", place)
    assert trailing[at].endswith(",") and (place == "end" or trailing[at].endswith(",,") or trailing[at + 1].startswith(","))
    assert (trailing[at + 1] == "}") == (place == "end")


def test_the_valid_wrapper_has_nine_members_and_every_comma(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE, tmp_path)
    for place in WRAPPER_PLACES:
        assert len(json.loads((tmp_path / wrapper_name("valid", place)).read_bytes())) == 9


@pytest.mark.parametrize("place,member", [("start", 0), ("middle", 4), ("end", 8)])
def test_unclosed_and_unterminated_wrappers_stop_at_their_place(tmp_path, place, member):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE, tmp_path)
    for kind in ("unclosed", "unterminated"):
        lines = wrapper_lines(tmp_path, kind, place)
        assert len(lines) == member + 2
        assert lines[-1].startswith(f'"k{member}"')
    assert not (tmp_path / wrapper_name("unclosed", "middle")).read_text().rstrip().endswith("}")
    assert (tmp_path / wrapper_name("unterminated", "end")).read_text().endswith('"unterminated')


def test_variants_cover_every_family_extension_and_newline(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE + len(HUGE_WIDTHS) + 300, tmp_path)
    names = [p.name for p in tmp_path.glob("variant_*")]
    assert {name.rsplit(".", 1)[1] for name in names} == {"csv", "tsv", "psv", "txt", "jsonl"}
    for tag in ("lf", "crlf", "cr", "bom", "late", "ragged"):
        assert any(f"_{tag}" in name for name in names)


def test_variant_tags_describe_the_bytes(tmp_path):
    write_corpus("delimited", 1, NAMED_BEFORE_HUGE + len(HUGE_WIDTHS) + 200, tmp_path)
    ends = {"lf": b"\n", "crlf": b"\r\n", "cr": b"\r"}
    for path in tmp_path.glob("variant_*"):
        data = path.read_bytes()
        assert data.startswith(b"\xef\xbb\xbf") == ("_bom" in path.name)
        newline = path.name.split("_")[2].split(".")[0]
        assert data.endswith(ends[newline])
        assert (b"\r" in data) == (newline != "lf")


def test_quoted_variants_parse_to_a_rectangle(tmp_path):
    write_corpus("delimited", 9, NAMED_BEFORE_HUGE + len(HUGE_WIDTHS) + 300, tmp_path)
    delimiters = {"csv": ",", "tsv": "\t", "psv": "|", "txt": ";"}
    checked = quoted_all = 0
    for path in tmp_path.glob("variant_*"):
        extension = path.suffix[1:]
        if extension == "jsonl" or "_ragged" in path.name:
            continue
        text = path.read_bytes().decode("utf-8-sig")
        rows = list(csv.reader(io.StringIO(text, newline=""), delimiter=delimiters[extension]))
        assert len({len(row) for row in rows}) == 1
        assert rows[0] == [f"c{c}" for c in range(len(rows[0]))]
        checked += 1
        quoted_all += text.startswith('"c0"')
    assert checked > 100 and 0 < quoted_all < checked


def test_ragged_variants_break_exactly_one_row(tmp_path):
    write_corpus("delimited", 9, NAMED_BEFORE_HUGE + len(HUGE_WIDTHS) + 300, tmp_path)
    ragged = [p for p in tmp_path.glob("variant_*_ragged*") if p.suffix != ".jsonl"]
    assert ragged
    for path in ragged:
        text = path.read_bytes().decode("utf-8-sig")
        rows = list(csv.reader(io.StringIO(text, newline=""), delimiter={"csv": ",", "tsv": "\t", "psv": "|", "txt": ";"}[path.suffix[1:]]))
        assert len({len(row) for row in rows}) == 2
    broken = [p for p in tmp_path.glob("variant_*_ragged.jsonl")]
    for path in broken:
        bad = []
        for line in path.read_bytes().decode("utf-8-sig").splitlines():
            try:
                json.loads(line)
            except ValueError:
                bad.append(line)
        assert len(bad) == 1
