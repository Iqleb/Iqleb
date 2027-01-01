import pyarrow as pa

from mockdata.corpus import write_corpus

FAMILY = "arrow_ipc_dictionaries"


def read(path):
    with pa.ipc.open_file(path) as reader:
        return reader.read_all()


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus(FAMILY, 3, 22, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 22
    for path in files:
        table = read(path)
        assert table.num_columns >= 1 and table.num_rows >= 1


def test_files_span_every_value_type_and_both_run_lengths(tmp_path):
    write_corpus(FAMILY, 3, 22, tmp_path)
    kinds = {path.stem.split("_", 3)[3] for path in tmp_path.iterdir()}
    assert len(kinds) == 22
    rows = sorted(read(path).num_rows for path in tmp_path.iterdir())
    assert rows[0] < 200 < rows[-1]
