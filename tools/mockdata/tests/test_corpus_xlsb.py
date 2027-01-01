import zipfile

from mockdata.corpus import write_corpus


def test_every_file_is_a_package_with_a_sheet_and_the_count_is_exact(tmp_path):
    write_corpus("xlsb", 5, 24, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 24
    for path in files:
        with zipfile.ZipFile(path) as archive:
            assert "xl/worksheets/sheet1.bin" in archive.namelist()
            assert "xl/sharedStrings.bin" in archive.namelist()


def test_files_span_every_kind(tmp_path):
    write_corpus("xlsb", 5, 12, tmp_path)
    names = [path.name for path in tmp_path.iterdir()]
    for tag in ("shared", "inline", "mixed"):
        assert any(tag in name for name in names), tag
