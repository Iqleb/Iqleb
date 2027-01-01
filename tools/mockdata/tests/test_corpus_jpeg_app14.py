import re
import struct

from mockdata.corpus import write_corpus
from mockdata.corpus.jpeg_app14 import cases

NAME = re.compile(r"jpeg_(\d{4})_(grey|three|four)_ids(\d)_adobe(none|\d+)_(jfif|nojfif)_(baseline|progressive)\.jpg")


def markers(data):
    at = 2
    while data[at] == 0xFF and data[at + 1] != 0xDA:
        length = struct.unpack(">H", data[at + 2:at + 4])[0]
        yield data[at + 1], data[at + 4:at + 2 + length]
        at += 2 + length


def test_every_combination_is_written_once_in_a_full_cycle(tmp_path):
    write_corpus("jpeg_app14", 5, len(cases()), tmp_path)
    tags = {NAME.fullmatch(path.name).groups()[1:] for path in tmp_path.iterdir()}
    assert len(tags) == len(cases()) == 216


def test_each_file_carries_the_jfif_adobe_and_frame_its_name_says(tmp_path):
    write_corpus("jpeg_app14", 6, len(cases()), tmp_path)
    for path in tmp_path.iterdir():
        _, layout, _, adobe, jfif, mode = NAME.fullmatch(path.name).groups()
        data = path.read_bytes()
        assert data[:2] == b"\xff\xd8" and data[-2:] == b"\xff\xd9"
        found = dict(markers(data))
        assert (0xE0 in found) == (jfif == "jfif")
        assert (0xEE in found) == (adobe != "none")
        if adobe != "none":
            assert found[0xEE][:5] == b"Adobe" and found[0xEE][-1] == int(adobe)
        frame = found[0xC2 if mode == "progressive" else 0xC0]
        assert frame[5] == {"grey": 1, "three": 3, "four": 4}[layout]
        assert (0xC0 in found) != (mode == "progressive")
