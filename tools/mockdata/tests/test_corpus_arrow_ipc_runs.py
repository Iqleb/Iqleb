import pyarrow as pa

from mockdata.corpus import write_corpus


def read(path):
    with pa.ipc.open_file(path) as reader:
        return reader.read_all()


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("arrow_ipc_runs", 5, 60, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 60
    for path in files:
        assert read(path).num_columns >= 1


def test_files_span_flat_nested_and_every_run_end_width(tmp_path):
    write_corpus("arrow_ipc_runs", 5, 120, tmp_path)
    shapes, widths = set(), set()
    for path in tmp_path.iterdir():
        schema = read(path).schema
        shapes.update(name.split("_", 1)[1] for name in schema.names)
        widths.update(str(field.type.run_end_type) for field in schema if isinstance(field.type, pa.RunEndEncodedType))
    assert shapes >= {"flat", "struct_of_runs", "list_of_runs"}
    assert widths == {"int16", "int32", "int64"}
