import math
import re

import pyarrow.parquet as pq

from mockdata.corpus import write_corpus
from mockdata.corpus.parquet_large import ROW_COUNTS, TRUNCATED_WIDTH, WRITERS
from mockdata.parquet_footer import (
    COLUMN_STATISTICS,
    CHUNK_METADATA,
    FOOTER_ROW_GROUPS,
    ROW_GROUP_COLUMNS,
    field,
    get_struct,
    rewrite_footer,
)

NAME = re.compile(r"large_\d{4}_(\d+)_(plain|nostats|inexact|truncated)\.parquet")
FAMILY = 16


def written(tmp_path, seed=1, count=FAMILY):
    write_corpus("parquet_large", seed, count, tmp_path)
    return {path.name: path for path in sorted(tmp_path.iterdir())}


def statistics_fields(path):
    data = path.read_bytes()
    size = int.from_bytes(data[-8:-4], "little")
    footer, _ = get_struct(data, len(data) - 8 - size)
    chunk = field(field(footer, FOOTER_ROW_GROUPS)[2][1][0], ROW_GROUP_COLUMNS)[2][1][1]
    statistics = field(field(chunk, CHUNK_METADATA)[2], COLUMN_STATISTICS)
    return None if statistics is None else {entry[0]: entry for entry in statistics[2]}


def test_one_cycle_covers_every_row_count_and_writer(tmp_path):
    seen = {(int(rows), writer) for rows, writer in (NAME.fullmatch(name).groups() for name in written(tmp_path))}
    assert seen == {(rows, writer) for rows in ROW_COUNTS for writer in WRITERS}


def test_files_hold_long_strings_nan_floats_lists_and_structs(tmp_path):
    for name, path in written(tmp_path).items():
        table = pq.read_table(path)
        assert table.num_rows == int(NAME.fullmatch(name).group(1)), name
        assert table.column_names == ["id", "s", "f", "l", "st"], name
        texts = [value for value in table.column("s").to_pylist() if value is not None]
        assert texts and all(40 <= len(value.encode()) <= 200 for value in texts), name
        floats = table.column("f").to_pylist()
        assert any(math.isnan(value) for value in floats) and any(not math.isnan(value) for value in floats), name
        assert {len(item) for item in table.column("l").to_pylist()} <= {0, 1, 2, 3}, name
        assert all(40 <= len(item["b"].encode()) <= 200 for item in table.column("st").to_pylist()), name


def test_each_writer_leaves_its_own_footer_statistics(tmp_path):
    for name, path in written(tmp_path).items():
        writer = NAME.fullmatch(name).group(2)
        statistics = statistics_fields(path)
        if writer == "nostats":
            assert statistics is None, name
            continue
        flags = {entry[0]: entry[1] for entry in statistics.values() if entry[0] in (7, 8)}
        assert flags == ({7: 1, 8: 1} if writer == "plain" else {}), name
        if writer == "truncated":
            assert len(statistics[5][2]) == len(statistics[6][2]) == TRUNCATED_WIDTH, name


def test_truncated_bounds_still_enclose_the_first_row_group(tmp_path):
    for name, path in written(tmp_path).items():
        if name.endswith("_truncated.parquet"):
            file = pq.ParquetFile(path)
            statistics = file.metadata.row_group(0).column(1).statistics
            values = [value.encode() for value in file.read_row_group(0).column("s").to_pylist() if value is not None]
            assert statistics.min.encode() <= min(values), name
            assert max(values) < statistics.max.encode(), name


def test_rewriting_a_footer_without_an_edit_gives_the_same_bytes(tmp_path):
    for path in written(tmp_path, count=4).values():
        assert rewrite_footer(path.read_bytes(), lambda statistics: None) == path.read_bytes()
