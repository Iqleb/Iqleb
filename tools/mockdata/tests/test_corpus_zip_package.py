import zipfile

from mockdata.corpus import write_corpus
from mockdata.corpus.zip_package import LAYOUTS, SCALE


def test_every_file_is_read_by_the_standard_library_at_two_sizes(tmp_path):
    write_corpus("zip-package", 5, 2 * len(LAYOUTS), tmp_path)
    sizes = []
    for path in sorted(tmp_path.iterdir()):
        with zipfile.ZipFile(path) as archive:
            assert archive.testzip() is None
            sizes.append(len(archive.infolist()))
    assert sizes[len(LAYOUTS) :] == [SCALE * size for size in sizes[: len(LAYOUTS)]]
