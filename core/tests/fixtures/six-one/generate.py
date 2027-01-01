import pathlib
import struct
import subprocess
import tempfile

HERE = pathlib.Path(__file__).parent
FRAMES = 200
RATE = 8000


def wav(mask):
    data = b"".join(struct.pack("<h", 1000 * (k + 1)) for k in range(7)) * FRAMES
    fmt = struct.pack("<HHIIHHHHI", 0xFFFE, 7, RATE, RATE * 14, 14, 16, 22, 16, mask)
    fmt += bytes.fromhex("0100000000001000800000aa00389b71")
    body = b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt
    body += b"data" + struct.pack("<I", len(data)) + data
    return b"RIFF" + struct.pack("<I", len(body)) + body


def ffmpeg(*arguments):
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-bitexact", *map(str, arguments)], check=True
    )


with tempfile.TemporaryDirectory() as folder:
    for name, mask, targets in [
        ("back", 0x13F, ["back.flac", "back.caf", "back.aiff"]),
        ("side", 0x70F, ["side.flac", "side.caf", "side.aiff"]),
    ]:
        source = pathlib.Path(folder) / f"{name}.wav"
        source.write_bytes(wav(mask))
        for target in targets:
            ffmpeg("-i", source, "-flags", "+bitexact", HERE / target)
    ffmpeg(
        *["-f", "lavfi", "-i", "color=c=red:s=16x16:r=40:d=0.025"],
        *["-i", pathlib.Path(folder) / "back.wav"],
        *["-c:v", "ffv1", "-c:a", "flac", HERE / "back.mkv"],
    )
