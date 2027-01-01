import struct
import zlib

from mockdata.corpus import write_corpus
from mockdata.corpus.stills import EXTENSIONS, KINDS, SIGNATURE


def test_every_kind_is_written_in_rotation_with_its_extension(tmp_path):
    write_corpus("stills", 3, 50, tmp_path)
    names = sorted(path.name for path in tmp_path.iterdir())
    for index, name in enumerate(names):
        kind = KINDS[index % len(KINDS)]
        assert name == f"image_{index:04d}_{kind}.{EXTENSIONS[kind]}"


def chunks(data):
    at = len(SIGNATURE)
    while at < len(data):
        length = struct.unpack(">I", data[at:at + 4])[0]
        kind = data[at + 4:at + 8]
        body = data[at + 8:at + 8 + length]
        (crc,) = struct.unpack(">I", data[at + 8 + length:at + 12 + length])
        assert crc == zlib.crc32(kind + body)
        yield kind, body
        at += 12 + length


def test_a_png_and_an_apng_are_chunk_sequences_with_valid_checksums(tmp_path):
    write_corpus("stills", 7, 60, tmp_path)
    for path in tmp_path.glob("*.png"):
        data = path.read_bytes()
        assert data.startswith(SIGNATURE)
        kinds = [kind for kind, _ in chunks(data)]
        assert kinds[0] == b"IHDR" and kinds[-1] == b"IEND"
        assert (b"acTL" in kinds) == path.name.endswith("_apng.png")


def test_an_apng_declares_as_many_frames_as_it_has_controls(tmp_path):
    write_corpus("stills", 8, 100, tmp_path)
    for path in tmp_path.glob("*_apng.png"):
        parts = list(chunks(path.read_bytes()))
        (declared,) = [struct.unpack(">I", body[:4])[0] for kind, body in parts if kind == b"acTL"]
        assert declared == sum(kind == b"fcTL" for kind, _ in parts)


def test_a_bmp_file_size_field_matches_its_length(tmp_path):
    write_corpus("stills", 9, 50, tmp_path)
    for path in tmp_path.glob("*.bmp"):
        data = path.read_bytes()
        assert data[:2] == b"BM"
        assert struct.unpack("<I", data[2:6])[0] == len(data)


def test_a_jpeg_and_a_webp_carry_their_markers_and_riff_size(tmp_path):
    write_corpus("stills", 10, 50, tmp_path)
    for path in tmp_path.glob("*.jpg"):
        data = path.read_bytes()
        assert data[:2] == b"\xff\xd8" and data[-2:] == b"\xff\xd9"
    for path in tmp_path.glob("*.webp"):
        data = path.read_bytes()
        assert data[:4] == b"RIFF" and data[8:12] == b"WEBP"
        assert struct.unpack("<I", data[4:8])[0] == len(data) - 8
