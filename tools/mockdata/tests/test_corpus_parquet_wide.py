import pyarrow.parquet as pq

from mockdata.corpus import write_corpus


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("parquet_wide", 3, 20, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 20
    for path in files:
        assert pq.read_metadata(path).num_columns >= 1


def test_files_span_narrow_and_wide_tables(tmp_path):
    write_corpus("parquet_wide", 4, 60, tmp_path)
    widths = {int(path.stem.rsplit("_", 1)[1]) for path in tmp_path.iterdir()}
    assert {1, 1_000, 10_000, 50_000} <= widths
