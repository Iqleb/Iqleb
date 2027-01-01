import pyarrow.orc as paorc
import pyarrow.parquet as pq
import pyarrow as pa

from mockdata.corpus import write_corpus


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("columnar_text", 3, 12, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 12
    for path in files:
        if path.suffix == ".parquet":
            assert pq.read_table(path).num_rows >= 1
        elif path.suffix == ".arrow":
            with pa.ipc.open_file(path) as reader:
                assert reader.read_all().num_rows >= 1
        else:
            assert paorc.read_table(str(path)).num_rows >= 1


def test_files_span_every_writer(tmp_path):
    write_corpus("columnar_text", 3, 16, tmp_path)
    names = {path.stem.split("_", 3)[3] if path.suffix != ".orc" else "orc" for path in tmp_path.iterdir()}
    assert names == {
        "parquet_dictionary",
        "parquet_plain",
        "parquet_delta",
        "ipc_plain",
        "ipc_dictionary",
        "orc",
        "parquet_one_value",
        "ipc_one_value",
    }
