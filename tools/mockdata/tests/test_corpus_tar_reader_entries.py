import gzip
import tarfile

from mockdata.corpus import write_corpus


def test_every_file_is_a_gzip_tar_with_links_to_earlier_members(tmp_path):
    write_corpus("tar-reader-entries", 5, 10, tmp_path)
    files = sorted(tmp_path.iterdir())
    assert len(files) == 10
    for path in files:
        with gzip.open(path) as stream, tarfile.open(fileobj=stream) as tar:
            seen = set()
            for member in tar.getmembers():
                if member.islnk():
                    assert member.linkname in seen
                seen.add(member.name)
