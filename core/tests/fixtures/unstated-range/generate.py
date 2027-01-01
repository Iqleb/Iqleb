import pathlib
import subprocess

HERE = pathlib.Path(__file__).parent
RANGE_FULL = bytes.fromhex("55b98102")
VOID = bytes.fromhex("ec820000")
X264 = "fullrange=on:colorprim=bt709:transfer=bt709:colormatrix=bt709"
X265 = "range=full:colorprim=bt709:transfer=bt709:colormatrix=bt709:log-level=none"
ENCODERS = {
    "h264": ["libx264", "-x264-params", X264],
    "hevc": ["libx265", "-x265-params", X265],
    "vp9": ["libvpx-vp9"],
}

for name, encoder in ENCODERS.items():
    path = HERE / f"full-{name}.mkv"
    source = "-f lavfi -i color=gray:s=64x48:r=10:d=0.3 -vf scale=out_range=pc -pix_fmt yuv420p"
    colour = "-color_range pc -colorspace bt709 -color_primaries bt709 -color_trc bt709"
    exact = "-map_metadata -1 -fflags +bitexact -flags:v +bitexact"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", *source.split(), "-c:v", *encoder]
        + [*colour.split(), *exact.split(), str(path)],
        check=True,
        stdin=subprocess.DEVNULL,
    )
    written = path.read_bytes()
    assert written.count(RANGE_FULL) == 1
    path.write_bytes(written.replace(RANGE_FULL, VOID))
