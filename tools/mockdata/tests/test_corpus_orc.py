import subprocess
import sys

import pyarrow as pa
import pyarrow.orc as po

from mockdata.corpus import write_corpus


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("orc", 5, 64, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 64
    for path in files:
        assert po.read_table(path).num_columns >= 1


def test_files_span_compressions_sub_microsecond_timestamps_decimal_widths_and_empty_tables(tmp_path):
    write_corpus("orc", 5, 160, tmp_path)
    compressions = {path.stem.rsplit("_", 1)[1] for path in tmp_path.iterdir()}
    sub_microsecond, whole_second, precisions, nested, empty = False, False, set(), False, False
    for path in tmp_path.iterdir():
        table = po.read_table(path)
        empty |= table.num_rows == 0
        for field in table.schema:
            if pa.types.is_timestamp(field.type):
                for item in table.column(field.name).cast(pa.int64()).to_pylist():
                    if item is not None:
                        sub_microsecond |= item % 1000 != 0
                        whole_second |= item % 1_000_000_000 == 0
            if pa.types.is_decimal(field.type):
                precisions.add(field.type.precision <= 18)
            nested |= pa.types.is_nested(field.type)
    assert compressions == {"uncompressed", "snappy", "zlib", "lz4", "zstd"}
    assert sub_microsecond and whole_second
    assert precisions == {True, False}
    assert nested and empty


def test_the_module_imports_on_a_host_without_tzset():
    script = "import time; vars(time).pop('tzset', None); import mockdata.corpus.orc"
    run = subprocess.run([sys.executable, "-c", script], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    assert run.returncode == 0, run.stderr
