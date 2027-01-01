import argparse
import pathlib
import subprocess
import sys
import tempfile

import numpy as np
import PIL
from PIL import Image, ImageCms, ImageOps

WIDTH, HEIGHT = 37, 23
SVG = """<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60" viewBox="0 0 80 60">
<rect width="80" height="60" fill="#204060"/>
<rect x="10" y="10" width="30" height="20" fill="#ff8000"/>
<path d="M50 10h20v40h-20z" fill="#00c040" fill-opacity="0.5"/>
<circle cx="25" cy="42" r="12" fill="#f0f0f0"/>
</svg>
"""
SIZES = [(16, 16), (48, 48), (256, 256)]
ORIENTATION = 274
EIGHT_BIT = ("png", "bmp", "tiff", "webp", "tga", "pnm", "qoi", "ico")


def pictures():
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    noise = np.random.default_rng(1)
    rgb = np.stack([x * 255 // (WIDTH - 1), y * 255 // (HEIGHT - 1), noise.integers(0, 256, x.shape)], 2).astype("u1")
    alpha = ((x * 7 + y * 11) % 256).astype("u1")
    rgba = np.dstack([rgb, alpha])
    grey = Image.fromarray(rgb[..., 2])
    masked = Image.fromarray(np.dstack([rgb // 64 * 85, np.where(alpha > 127, 255, 0).astype("u1")]))
    return {
        "rgb": Image.fromarray(rgb),
        "rgba": Image.fromarray(rgba),
        "grey": grey,
        "grey alpha": Image.fromarray(np.dstack([rgb[..., 2], alpha])),
        "grey 16": Image.fromarray(noise.integers(0, 65536, x.shape).astype("u2")),
        "palette": Image.fromarray(rgb).quantize(40),
        "masked": masked.quantize(200).convert("RGBA"),
        "bilevel": grey.convert("1"),
        "smooth": Image.fromarray(np.stack([x * 6, y * 10, (x + y) * 4], 2).astype("u1")),
        "square": Image.fromarray(np.kron(rgb[:16, :16], np.ones((8, 8, 1), "u1"))),
        "icons": Image.fromarray(np.kron(rgb[:16, :16], np.ones((16, 16, 1), "u1"))),
    }


PILLOW = {
    "palette.png": ("palette", {}),
    "bilevel.png": ("bilevel", {}),
    "baseline.jpg": ("rgb", {"quality": 90}),
    "progressive.jpg": ("rgb", {"progressive": True, "subsampling": 0}),
    "grey.jpg": ("grey", {}),
    "rgb.bmp": ("rgb", {}),
    "rgba.bmp": ("rgba", {}),
    "palette.bmp": ("palette", {}),
    "bilevel.bmp": ("bilevel", {}),
    "palette.gif": ("palette", {}),
    "raw.tif": ("rgb", {}),
    "lzw.tif": ("rgba", {"compression": "tiff_lzw"}),
    "deflate.tif": ("palette", {"compression": "tiff_adobe_deflate"}),
    "packbits.tif": ("grey", {"compression": "packbits"}),
    "group4.tif": ("bilevel", {"compression": "group4"}),
    "jpeg.tif": ("rgb", {"compression": "jpeg"}),
    "grey16.tif": ("grey 16", {}),
    "lossless.webp": ("rgba", {"lossless": True, "exact": True}),
    "lossy.webp": ("rgba", {"quality": 90}),
    "rle.tga": ("rgba", {"compression": "tga_rle"}),
    "grey.tga": ("grey", {}),
    "rgb.ppm": ("rgb", {}),
    "grey16.pgm": ("grey 16", {}),
    "bilevel.pbm": ("bilevel", {}),
    "rgba.qoi": ("rgba", {}),
    "rgb.ico": ("rgb", {}),
}
MAGICK = {
    "interlaced.png": ("rgb", ["-interlace", "PNG"]),
    "tiled.tif": ("rgb", ["-define", "tiff:tile-geometry=16x16", "-compress", "LZW"]),
    "cmyk.tif": ("rgb", ["-colorspace", "CMYK"]),
    "ascii.ppm": ("rgb", ["-compress", "none"]),
    "rgba.pam": ("rgba", []),
    "rgb.psd": ("rgb", []),
    "rle.psd": ("rgba", ["-compress", "RLE"]),
    "deep.psd": ("rgb", ["-depth", "16"]),
    "rgb.psb": ("rgb", []),
}
SMALL_STEPS = {"baseline.jpg": 3, "progressive.jpg": 3, "grey.jpg": 3, "jpeg.tif": 3, "cmyk.tif": 1}


def tool(*args):
    return subprocess.run([str(arg) for arg in args], capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=120).stdout


def samples(picture):
    return np.asarray(picture if picture.mode.startswith("I") else picture.convert("RGBA")).astype(int)


def by_pillow(path):
    with Image.open(path) as picture:
        if getattr(picture, "n_frames", 1) > 1 or picture.getexif().get(ORIENTATION, 1) != 1:
            raise ValueError("more than one frame, or an orientation left to apply")
        return samples(picture)


def by_magick(path):
    width, height = map(int, tool("identify", "-format", "%w %h\n", path).splitlines()[0].split())
    return np.frombuffer(tool("convert", f"{path}[0]", "-depth", "8", "rgba:-"), "u1").reshape(height, width, 4).astype(int)


def difference(got, want, step=0):
    if got.shape != want.shape:
        return [f"shape {got.shape} instead of {want.shape}"]
    most = int(abs(got - want).max())
    return [] if most <= step else [f"a sample is {most} off, {step} allowed"]


def on_white(picture):
    pixels = samples(picture)
    alpha = pixels[..., 3:]
    return np.dstack([np.rint((pixels[..., :3] * alpha + 255 * (255 - alpha)) / 255), np.full(alpha.shape, 255)]).astype(int)


class Run:
    def __init__(self, binary, work):
        self.binary = binary
        self.work = work
        self.problems = []
        self.checks = 0

    def iqleb(self, *args):
        run = subprocess.run([self.binary, "convert", *map(str, args)], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
        if run.returncode != 0:
            raise ValueError(f"{run.stdout}{run.stderr}".strip())

    def convert(self, source, target):
        out = self.work / f"{source.name}.out.{target}"
        out.unlink(missing_ok=True)
        self.iqleb(source, "--to", target, "-o", out)
        return out

    def check(self, label, compare):
        self.checks += 1
        try:
            found = compare()
        except Exception as error:
            found = [f"{type(error).__name__}: {error}"]
        print(f"{'DIFF' if found else 'PASS':5} {label}")
        self.problems.extend(f"{label}: {problem}" for problem in found)


def reading(run, made):
    for name, (picture, options) in PILLOW.items():
        made[picture].save(run.work / name, **options)
    for name, (picture, options) in MAGICK.items():
        source = run.work / "magick-source.png"
        made[picture].save(source)
        tool("convert", source, *options, run.work / name)
    for name in [*PILLOW, *MAGICK]:
        path = run.work / name
        reader = by_magick if path.suffix in (".pam", ".psd", ".psb") else by_pillow
        maker = "Pillow" if name in PILLOW else "ImageMagick"
        run.check(f"read {name} by {maker}", lambda: difference(by_pillow(run.convert(path, "png")), reader(path), SMALL_STEPS.get(name, 0)))


def writing(run, made):
    for name in ("rgb", "rgba", "grey", "grey alpha", "palette", "masked", "bilevel"):
        source = run.work / f"write {name}.png"
        made[name].save(source)
        want = samples(made[name])
        for target in EIGHT_BIT:
            reader = by_magick if target == "pnm" else by_pillow
            run.check(f"write {name} to {target}", lambda: difference(reader(run.convert(source, target)), want))
    for name, target, want, step in (
        ("smooth", "jpg", samples(made["smooth"]), 5),
        ("palette", "gif", samples(made["palette"]), 0),
        ("masked", "gif", samples(made["masked"]), 0),
        ("square", "icns", samples(made["square"]), 0),
        ("grey 16", "png", samples(made["grey 16"]), 0),
        ("grey 16", "tiff", samples(made["grey 16"]), 0),
        ("grey 16", "pnm", samples(made["grey 16"]), 0),
    ):
        source = run.work / f"write {name}.png"
        made[name].save(source)
        run.check(f"write {name} to {target}", lambda: difference(by_pillow(run.convert(source, target)), want, step))
    faded = Image.fromarray(np.dstack([np.asarray(made["smooth"]), np.asarray(made["smooth"])[..., 0] + 30]))
    source = run.work / "write faded.png"
    faded.save(source)
    run.check("write faded to jpg on white", lambda: difference(by_pillow(run.convert(source, "jpg")), on_white(faded), 7))


def pdf(run, made):
    for name in ("rgb", "rgba", "grey", "bilevel"):
        source = run.work / f"write {name}.png"

        def compare():
            for old in run.work.glob("page-*.png"):
                old.unlink()
            out = run.convert(source, "pdf")
            tool("pdfimages", "-png", out, run.work / "page")
            got = by_pillow(run.work / "page-000.png")
            if name == "rgba":
                got[..., 3] = by_pillow(run.work / "page-001.png")[..., 0]
            tool("pdftoppm", "-png", "-r", 960, "-singlefile", out, run.work / "drawn")
            drawn = by_pillow(run.work / "drawn.png")
            if drawn.shape[:2] != (HEIGHT * 10, WIDTH * 10):
                return [f"a page of {drawn.shape}"]
            return difference(got, samples(made[name])) + difference(drawn[5::10, 5::10], on_white(made[name]), 1 if name == "rgba" else 0)

        run.check(f"write {name} to pdf", compare)


def frames(run, made):
    base = np.asarray(made["palette"].convert("RGB"))
    pages = [Image.fromarray(np.roll(base, step * 5, 1)) for step in range(3)]
    for name, options in (("pages.tif", {}), ("frames.gif", {"duration": 100}), ("frames.webp", {"duration": 100, "lossless": True}), ("frames.png", {"duration": 100}), ("icons.ico", None)):
        path = run.work / name
        if options is None:
            made["icons"].save(path, sizes=SIZES)
            with Image.open(path) as icon:
                want = [samples(icon.ico.getimage(size)) for size in SIZES]
        else:
            pages[0].save(path, save_all=True, append_images=pages[1:], **options)
            want = [samples(page) for page in pages]

        def compare():
            folder = run.work / f"{name}-frames"
            folder.mkdir()
            run.iqleb(path, "--to", "png", "--page", "all", "--output-dir", folder)
            got = sorted(folder.iterdir())
            if len(got) != len(want):
                return [f"{len(got)} files instead of {len(want)}"]
            return [f"{file.name}: {problem}" for file, page in zip(got, want) for problem in difference(by_pillow(file), page)]

        run.check(f"every frame of {name}", compare)


def properties(run, made):
    for turn in range(2, 9):
        exif = Image.Exif()
        exif[ORIENTATION] = turn
        path = run.work / f"turned-{turn}.jpg"
        made["rgb"].save(path, exif=exif, quality=95, subsampling=0)
        with Image.open(path) as picture:
            want = samples(ImageOps.exif_transpose(picture))
        run.check(f"EXIF orientation {turn}", lambda: difference(by_pillow(run.convert(path, "png")), want, 3))
    profile = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
    for kind in ("jpg", "png", "tif", "webp"):
        path = run.work / f"profile.{kind}"
        made["smooth"].save(path, icc_profile=profile, dpi=(300, 300))
        for target in ("png", "jpg", "tiff", "webp"):

            def compare():
                with Image.open(run.convert(path, target)) as picture:
                    kept = picture.info.get("icc_profile") == profile
                    dots = picture.info.get("dpi")
                found = [] if kept else ["the colour profile differs"]
                if "webp" not in (kind, target) and (dots is None or any(abs(float(value) - 300) > 0.01 for value in dots)):
                    found.append(f"resolution {dots}")
                return found

            run.check(f"colour profile and resolution, {kind} to {target}", compare)


def vector(run):
    source = run.work / "drawing.svg"
    source.write_text(SVG, encoding="utf-8")
    reference = run.work / "rsvg.png"
    tool("rsvg-convert", source, "-o", reference)
    y, x = np.mgrid[0:60, 0:80]
    rim = abs(np.hypot(x + 0.5 - 25, y + 0.5 - 42) - 12) < 1

    def compare(got, fill, edge):
        want = by_pillow(reference)
        if got.shape != want.shape:
            return difference(got, want)
        return difference(got[~rim], want[~rim], fill) + difference(got[rim], want[rim], edge)

    def printed():
        out = run.convert(source, "pdf")
        tool("pdftoppm", "-png", "-r", "96", "-singlefile", out, run.work / "drawn")
        return compare(by_pillow(run.work / "drawn.png"), 1, 48)

    run.check("drawing.svg to png", lambda: compare(by_pillow(run.convert(source, "png")), 0, 12))
    run.check("drawing.svg to pdf", printed)


def main():
    parser = argparse.ArgumentParser(description="Check picture conversions against Pillow, ImageMagick, librsvg and poppler.")
    parser.add_argument("binary")
    args = parser.parse_args()
    print(f"Pillow {PIL.__version__}, {tool('convert', '-version').split()[2].decode()} ImageMagick, {tool('rsvg-convert', '--version').decode().strip()}")
    with tempfile.TemporaryDirectory() as temporary:
        run = Run(str(pathlib.Path(args.binary).resolve()), pathlib.Path(temporary).resolve())
        made = pictures()
        reading(run, made)
        writing(run, made)
        pdf(run, made)
        frames(run, made)
        properties(run, made)
        vector(run)
    print(f"{run.checks} checks, {len(run.problems)} problems")
    for problem in run.problems:
        print(problem, file=sys.stderr)
    return 1 if run.problems else 0


if __name__ == "__main__":
    sys.exit(main())
