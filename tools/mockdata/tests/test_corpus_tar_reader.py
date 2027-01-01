import gzip
import tarfile

from mockdata.corpus import write_corpus


def test_every_file_is_a_gzip_tar_with_links_to_earlier_files(tmp_path):
    write_corpus("tar-reader", 5, 10, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 10
    for path in files:
        with gzip.open(path) as stream, tarfile.open(fileobj=stream) as tar:
            members = tar.getmembers()
            names = [member.name for member in members if member.isfile()]
            links = [member for member in members if member.islnk()]
            assert links
            assert all(link.linkname in names for link in links)
