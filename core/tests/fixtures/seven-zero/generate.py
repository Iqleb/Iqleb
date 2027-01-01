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


with tempfile.TemporaryDirectory() as folder:
    source = pathlib.Path(folder) / "seven.wav"
    source.write_bytes(wav(0x637))
    for target in ["seven.flac", "seven.caf", "seven.aiff"]:
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-bitexact", "-i", source]
            + ["-flags", "+bitexact", HERE / target],
            check=True,
        )
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-bitexact", "-f", "lavfi"]
        + ["-i", "color=c=red:s=16x16:r=40:d=0.025", "-i", source]
        + ["-c:v", "ffv1", "-c:a", "flac", HERE / "seven.mkv"],
        check=True,
    )
