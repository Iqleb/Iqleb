import pathlib
import subprocess

HERE = pathlib.Path(__file__).parent

subprocess.run(
    ["ffmpeg", "-nostdin", "-v", "error", "-y", "-bitexact", "-f", "lavfi"]
    + ["-i", "aevalsrc=0.1|0.2|0.3|0.4|0.5|0.6:c=6.0:s=8000:d=0.025"]
    + ["-c:a", "flac", "-sample_fmt", "s16", "-flags", "+bitexact"]
    + [HERE / "six.mkv"],
    check=True,
)
