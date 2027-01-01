import pyarrow as pa

from mockdata.corpus import write_corpus


def read(path):
    with pa.ipc.open_file(path) as reader:
        return reader.read_all()


def test_every_file_is_readable_and_the_count_is_exact(tmp_path):
    write_corpus("arrow_ipc", 5, 60, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 60
    for path in files:
        assert read(path).num_columns >= 1


def test_files_span_lists_views_and_nested_views(tmp_path):
    write_corpus("arrow_ipc", 5, 120, tmp_path)
    shapes = set()
    for path in tmp_path.iterdir():
        shapes.update(name.split("_", 1)[1] for name in read(path).schema.names)
    assert shapes >= {"list", "large_list", "list_view", "large_list_view", "view_of_view", "struct_of_view", "plain"}
