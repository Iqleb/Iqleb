import zipfile

from mockdata.corpus import write_corpus


def test_every_file_is_a_zip_with_its_main_part_and_the_count_is_exact(tmp_path):
    write_corpus("workbook", 5, 30, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 30
    main = {"ods": "content.xml", "xlsx": "xl/worksheets/sheet1.xml", "xlsm": "xl/worksheets/sheet1.xml"}
    for path in files:
        with zipfile.ZipFile(path) as archive:
            assert main[path.suffix[1:]] in archive.namelist()


def test_files_span_kinds_and_both_compression_methods(tmp_path):
    write_corpus("workbook", 5, 60, tmp_path)
    kinds, methods = set(), set()
    for path in tmp_path.iterdir():
        kinds.add(path.suffix)
        with zipfile.ZipFile(path) as archive:
            methods.update(info.compress_type for info in archive.infolist() if info.filename != "mimetype")
    assert kinds == {".ods", ".xlsx", ".xlsm"}
    assert methods == {zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED}
