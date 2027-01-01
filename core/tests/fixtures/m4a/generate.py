import struct
import subprocess
import sys
import tempfile
import wave
import zlib
from pathlib import Path

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent


def sample(frame, channel, bits):
    amp = 1 << (bits - 2)
    saw = (frame * (channel + 1) * 97) % (2 * amp) - amp
    noise = ((frame * 7919 + channel * 104729) * 2654435761 % 4294967296) % 64 - 32
    return saw + noise


def full_scale(frame, channel, bits):
    state = (frame * 7919 + channel * 104729 + 1) * 2654435761 % 4294967296
    return state % (1 << bits) - (1 << (bits - 1))


def gaps(frame, channel, bits):
    return 0 if 1000 <= frame < 5000 or frame >= 7000 else sample(frame, channel, bits)


def write_wav(path, rate, channels, bits, frames, signal):
    width = bits // 8
    data = bytearray()
    for frame in range(frames):
        for channel in range(channels):
            data += signal(frame, channel, bits).to_bytes(width, "little", signed=True)
    with wave.open(str(path), "wb") as out:
        out.setnchannels(channels)
        out.setsampwidth(width)
        out.setframerate(rate)
        out.writeframes(bytes(data))


def png():
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    pixels = b"".join(b"\x00" + bytes([x * 60, 255 - x * 60, 128]) * 4 for x in range(4))
    header = struct.pack(">IIBBBBB", 4, 4, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b"")


def ffmpeg(*args):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], check=True, stdin=subprocess.DEVNULL)


FIXTURES = [
    ("stereo16", 44100, 2, 16, 10000, sample, None),
    ("mono24", 48000, 1, 24, 5000, sample, None),
    ("surround16", 48000, 6, 16, 4500, sample, "5.1"),
    ("octo16", 44100, 8, 16, 3000, sample, "7.1(wide)"),
    ("noise16", 44100, 2, 16, 2000, full_scale, None),
    ("stereo24", 48000, 2, 24, 6000, sample, None),
    ("gaps16", 44100, 2, 16, 9000, gaps, None),
]

with tempfile.TemporaryDirectory() as scratch:
    scratch = Path(scratch)
    for name, rate, channels, bits, frames, signal, layout in FIXTURES:
        source = scratch / f"{name}.wav"
        write_wav(source, rate, channels, bits, frames, signal)
        mapping = ["-af", f"channelmap=channel_layout={layout}"] if layout else []
        sample_format = ["-sample_fmt", "s32p"] if bits == 24 else []
        ffmpeg("-i", str(source), *mapping, "-c:a", "alac", *sample_format, str(OUT / f"{name}.m4a"))

    source = scratch / "tagged.wav"
    write_wav(source, 44100, 2, 16, 3000, sample)
    cover = scratch / "cover.png"
    cover.write_bytes(png())
    ffmpeg(
        "-i", str(source), "-i", str(cover), "-map", "0", "-map", "1", "-c:a", "alac", "-c:v", "copy",
        "-disposition:v", "attached_pic",
        "-metadata", "title=Tést title", "-metadata", "artist=An artist", "-metadata", "album=An album",
        "-metadata", "album_artist=Album artist", "-metadata", "track=3/12", "-metadata", "disc=1/2",
        "-metadata", "date=2011-05-01", "-metadata", "genre=Ambient", "-metadata", "comment=A comment",
        str(OUT / "tagged.m4a"),
    )

    ffmpeg("-f", "lavfi", "-i", "sine=f=440:d=0.2:r=44100", "-c:a", "aac", str(OUT / "aac-lc.m4a"))
