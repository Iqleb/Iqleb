import zipfile

from mockdata.corpus import write_corpus


def test_every_file_is_a_zip_that_passes_its_own_checks(tmp_path):
    write_corpus("zip-reader", 5, 10, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 10
    for path in files:
        with zipfile.ZipFile(path) as archive:
            assert archive.testzip() is None
            assert len(archive.infolist()) >= 8
