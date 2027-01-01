from mockdata.corpus import write_corpus
from mockdata.corpus.avro import CODECS


def test_every_codec_is_written_and_every_file_has_the_container_magic(tmp_path):
    write_corpus("avro", 3, 24, tmp_path)
    codecs = set()
    for path in tmp_path.iterdir():
        assert path.read_bytes().startswith(b"Obj\x01")
        codecs.add(path.stem.rsplit("_", 1)[1])
    assert codecs == set(CODECS)
