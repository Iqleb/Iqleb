from mockdata.corpus import write_corpus

OLE_MAGIC = bytes([0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])


def test_every_file_is_a_compound_file_and_the_count_is_exact(tmp_path):
    write_corpus("xls", 5, 80, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 80
    assert all(path.read_bytes().startswith(OLE_MAGIC) for path in files)


def test_files_span_both_versions_and_every_shape(tmp_path):
    write_corpus("xls", 5, 200, tmp_path)
    names = [path.name for path in tmp_path.iterdir()]
    for tag in ("biff5", "biff8", "plain", "short", "name", "text"):
        assert any(tag in name for name in names), tag
