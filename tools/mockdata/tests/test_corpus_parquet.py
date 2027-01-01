import pyarrow.parquet as pq

from mockdata.corpus import write_corpus


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("parquet", 5, 80, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 80
    for path in files:
        table = pq.read_table(path)
        assert table.num_columns >= 1


def test_files_span_codecs_nulls_and_types(tmp_path):
    write_corpus("parquet", 5, 120, tmp_path)
    codecs, kinds, row_counts = set(), set(), set()
    for path in tmp_path.iterdir():
        meta = pq.ParquetFile(path).metadata
        row_counts.add(meta.num_rows)
        if meta.num_rows:
            codecs.add(meta.row_group(0).column(0).compression)
        kinds.update(name.split("_", 1)[1] for name in pq.read_schema(path).names)
    assert codecs >= {"UNCOMPRESSED", "SNAPPY", "GZIP", "ZSTD"}
    assert kinds >= {"int32", "int64", "float64", "bool", "string", "binary", "date32", "timestamp", "decimal", "list", "struct"}
    assert 0 in row_counts and max(row_counts) > 100


def test_writer_options_vary_across_files(tmp_path):
    write_corpus("parquet", 5, 120, tmp_path)
    dictionary, stats, groups, all_null = set(), set(), set(), False
    for path in tmp_path.iterdir():
        file = pq.ParquetFile(path)
        meta = file.metadata
        groups.add(meta.num_row_groups > 1)
        if not meta.num_rows:
            continue
        column = meta.row_group(0).column(0)
        table = file.read()
        for index, name in enumerate(table.column_names):
            if name.endswith(("_int64", "_string")) and table[index].null_count < meta.num_rows:
                dictionary.add(any("DICTIONARY" in encoding for encoding in meta.row_group(0).column(index).encodings))
        stats.add(column.is_stats_set)
        all_null |= any(c.null_count == len(c) for c in table.columns)
    assert dictionary == {True, False}
    assert stats == {True, False}
    assert groups == {True, False}
    assert all_null
