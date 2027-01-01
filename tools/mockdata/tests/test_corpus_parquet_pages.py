import pyarrow.parquet as pq

from mockdata.corpus import write_corpus


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("parquet-pages", 3, 60, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 60
    for path in files:
        assert pq.read_table(path).num_columns == 5


def test_files_span_codecs_and_delta_encodings(tmp_path):
    write_corpus("parquet-pages", 3, 120, tmp_path)
    codecs, encodings = set(), set()
    for path in tmp_path.iterdir():
        meta = pq.ParquetFile(path).metadata
        if not meta.num_rows:
            continue
        for index in range(meta.num_columns):
            column = meta.row_group(0).column(index)
            codecs.add(column.compression)
            encodings.update(column.encodings)
    assert codecs >= {"UNCOMPRESSED", "SNAPPY", "GZIP", "ZSTD", "BROTLI"}
    assert encodings >= {"DELTA_BINARY_PACKED", "DELTA_BYTE_ARRAY", "DELTA_LENGTH_BYTE_ARRAY", "PLAIN"}
