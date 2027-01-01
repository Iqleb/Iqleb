import struct
import zlib

from mockdata.corpus import write_corpus
from mockdata.corpus.images import KINDS


def test_every_kind_appears_once_per_rotation(tmp_path):
    write_corpus("images", 1, len(KINDS), tmp_path)
    suffixes = sorted(path.suffix for path in tmp_path.iterdir())
    assert suffixes.count(".png") == 15
    assert suffixes.count(".bmp") == 3
    assert suffixes.count(".gif") == 2
    assert suffixes.count(".tif") == 5


def test_a_png_declares_its_layout_and_inflates_to_its_rows(tmp_path):
    write_corpus("images", 1, 15, tmp_path)
    for path in tmp_path.glob("png_*.png"):
        data = path.read_bytes()
        width, height, depth, colour_type = struct.unpack(">IIBB", data[16:26])
        assert f"png_c{colour_type}_d{depth}_{width}x{height}_" in path.name
        start = data.index(b"IDAT") + 4
        length = struct.unpack(">I", data[start - 8 : start - 4])[0]
        rows = zlib.decompress(data[start : start + length])
        channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour_type]
        assert len(rows) == height * (1 + (width * channels * depth + 7) // 8)
