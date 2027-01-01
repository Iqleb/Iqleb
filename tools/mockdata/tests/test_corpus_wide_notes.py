import csv
import io
import zipfile

from mockdata.corpus import write_corpus
from mockdata.corpus.wide_notes import KINDS, LATE_WIDTHS, SAMPLE_ROWS, WIDTHS


def test_every_kind_is_written_with_a_width_from_its_list(tmp_path):
    write_corpus("wide_notes", 3, 60, tmp_path)
    seen = set()
    for path in tmp_path.iterdir():
        _, _, kind, width = path.stem.split("_")
        seen.add(kind)
        allowed = LATE_WIDTHS if kind == "late" else WIDTHS
        assert int(width[1:]) in allowed
    assert seen == set(KINDS)


def test_a_late_file_holds_a_sample_of_ones_then_the_late_row(tmp_path):
    write_corpus("wide_notes", 5, 1, tmp_path)
    (path,) = tmp_path.iterdir()
    rows = list(csv.reader(io.StringIO(path.read_text())))
    assert len(rows) == 1 + SAMPLE_ROWS + 2
    assert set(rows[1]) == {"1"}
    assert set(rows[SAMPLE_ROWS]) == {"1"}
    assert set(rows[SAMPLE_ROWS + 1]) != {"1"}


def test_a_formula_workbook_is_a_zip_with_one_sheet(tmp_path):
    write_corpus("wide_notes", 6, 5, tmp_path)
    (book,) = [p for p in tmp_path.iterdir() if p.suffix == ".xlsx"]
    with zipfile.ZipFile(book) as archive:
        assert "xl/worksheets/sheet1.xml" in archive.namelist()
        assert "<f>1+1</f>" in archive.read("xl/worksheets/sheet1.xml").decode()
