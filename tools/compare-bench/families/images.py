import random
import re
import subprocess

from harness import Case, Plan

from .common import IMAGE_PYTHON, MAGICK, VIPS, command, common_versions, filee, generate, iqleb, rustyfiles

WIDTH, HEIGHT = 4000, 3000
DECODER_ROUNDING_PSNR = 50
PNG_EFFORT = "PNG writers spend different effort by default, so read time together with output size."


def photo(target):
    from PIL import Image, ImageDraw, ImageFilter

    chooser = random.Random(1337)
    base = Image.merge("RGB", [
        Image.linear_gradient("L").resize((WIDTH, HEIGHT)),
        Image.linear_gradient("L").rotate(90).resize((WIDTH, HEIGHT)),
        Image.radial_gradient("L").resize((WIDTH, HEIGHT)),
    ])
    draw = ImageDraw.Draw(base)
    for _ in range(400):
        x, y = chooser.randrange(WIDTH), chooser.randrange(HEIGHT)
        radius = chooser.randrange(10, 220)
        colour = tuple(chooser.randrange(256) for _ in range(3))
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=colour)
    grain = Image.frombytes("RGB", (WIDTH, HEIGHT), chooser.randbytes(WIDTH * HEIGHT * 3))
    Image.blend(base.filter(ImageFilter.GaussianBlur(1.2)), grain, 0.06).save(target)


def resave(source, **options):
    def build(target):
        from PIL import Image

        Image.open(source).save(target, **options)

    return build


def compared(reference, lossless=False):
    def check(path):
        from PIL import Image, ImageChops, ImageStat
        import math

        Image.MAX_IMAGE_PIXELS = None
        produced = Image.open(path)
        produced.load()
        expected = Image.open(reference).convert("RGB")
        if produced.size != expected.size:
            raise ValueError(f"size {produced.size}, expected {expected.size}")
        produced = produced.convert("RGB")
        squares = ImageStat.Stat(ImageChops.difference(produced, expected)).sum2
        error = sum(squares) / (3 * expected.width * expected.height)
        if error == 0:
            return "pixel-exact"
        quality = 10 * math.log10(255 * 255 / error)
        if quality < 25:
            raise ValueError(f"PSNR {quality:.1f} dB is too low")
        if lossless and quality < DECODER_ROUNDING_PSNR:
            return f"LOSSY, PSNR {quality:.1f} dB, not the same work as a lossless output"
        return f"PSNR {quality:.1f} dB"

    return check


def check_pdf(path):
    data = path.read_bytes()
    if not data.startswith(b"%PDF-"):
        raise ValueError("not a PDF")
    info = subprocess.run(["/usr/bin/pdfinfo", path], capture_output=True, text=True, check=True).stdout
    found = int(re.search(r"Pages:\s+(\d+)", info).group(1))
    if found != 1:
        raise ValueError(f"{found} pages, expected 1")
    listing = subprocess.run(["/usr/bin/pdfimages", "-list", path], capture_output=True, text=True, check=True).stdout
    if re.search(r"\s(jpeg|jpx)\s", listing):
        return "LOSSY, 1 page with a JPEG image, not the same work as a lossless embed"
    return "1 page, lossless image"


def pillow(suffix, statement):
    code = f"import sys; from PIL import Image; Image.MAX_IMAGE_PIXELS=None; im=Image.open(sys.argv[1]); {statement}"
    return command(suffix, lambda s, o: [IMAGE_PYTHON, "-I", "-c", code, s, o])


def tools(paths, suffix, pillow_statement, magick_options=(), vips_save=""):
    return {
        "iqleb": iqleb(paths, suffix),
        "imagemagick": command(suffix, lambda s, o: [MAGICK, s, *magick_options, o]),
        "libvips": command(suffix, lambda s, o: [VIPS, "copy", s, f"{o}{vips_save}"]),
        "pillow": pillow(suffix, pillow_statement),
        "filee": filee(paths, suffix),
        "rustyfiles": rustyfiles(paths, suffix),
    }


def cases(corpus, paths):
    png = generate(corpus / "photo.png", photo)
    jpg = generate(corpus / "photo.jpg", resave(png, quality=90))
    tiff = generate(corpus / "photo.tiff", resave(png, compression="tiff_deflate"))
    bmp = generate(corpus / "photo.bmp", resave(png))
    size = f"{WIDTH}x{HEIGHT}"
    plain = "im.save(sys.argv[2])"
    lossless_webp = tools(paths, "webp", "im.save(sys.argv[2], lossless=True)",
                          ("-define", "webp:lossless=true"), "[lossless=true]")
    pdf_tools = tools(paths, "pdf", "im.save(sys.argv[2])")
    del pdf_tools["libvips"]
    batch = [generate(corpus / f"frame{index:02}.png", resave(png)) for index in range(12)]

    def batch_check(reference):
        one = compared(reference)

        def check(path):
            produced = sorted(path.rglob("*.jpg"))
            if len(produced) != len(batch):
                raise ValueError(f"{len(produced)} outputs, expected {len(batch)}")
            return f"{len(produced)} files, first {one(produced[0])}"

        return check

    def batch_plan(builder):
        def plan(inputs, out):
            argv, env, output = builder(inputs, out)
            return Plan(argv, output, env=env)

        return plan

    home = {"DISPLAY": "", "WAYLAND_DISPLAY": ""}
    batch_tools = {
        "iqleb": batch_plan(lambda i, o: ([paths["iqleb"], "convert", *i, "--to", "jpg", "--output-dir", o], {}, o)),
        "imagemagick": batch_plan(lambda i, o: (["/usr/bin/mogrify", "-format", "jpg", "-quality", "90", "-path", o, *i], {}, o)),
        "filee": batch_plan(lambda i, o: ([paths["filee"], "convert", *i, "--to", "jpg", "-o", o, "--overwrite", "--quiet"], {}, o)),
        "rustyfiles": batch_plan(lambda i, o: ([paths["rustyfiles"], "convert", *i, "--to", "jpg"], {**home, "HOME": str(o)}, i[0].parent)),
    }

    return [
        Case("png_to_jpg", "images", f"PNG to JPEG, quality 90 ({size})", [png],
             tools(paths, "jpg", "im.convert('RGB').save(sys.argv[2], quality=90, subsampling=0)", ("-quality", "90"), "[Q=90]"), compared(png),
             "All writers use quality 90 without chroma subsampling."),
        Case("jpg_to_png", "images", f"JPEG to PNG ({size})", [jpg], tools(paths, "png", plain), compared(jpg, lossless=True),
             PNG_EFFORT),
        Case("png_to_webp_lossless", "images", f"PNG to WebP ({size})", [png], lossless_webp, compared(png, lossless=True),
             "Iqleb writes lossless WebP. ImageMagick, libvips and Pillow are set to lossless. A tool whose command line has no lossless switch is marked LOSSY and not ranked. Writers spend different effort by default, so read time together with output size."),
        Case("tiff_to_png", "images", f"TIFF to PNG ({size})", [tiff], tools(paths, "png", plain), compared(tiff, lossless=True),
             PNG_EFFORT),
        Case("png_to_bmp", "images", f"PNG to BMP ({size})", [png], tools(paths, "bmp", plain), compared(png, lossless=True)),
        Case("bmp_to_png", "images", f"BMP to PNG ({size})", [bmp], tools(paths, "png", plain), compared(bmp, lossless=True),
             PNG_EFFORT),
        Case("png_to_pdf", "images", f"PNG to PDF ({size})", [png], pdf_tools, check_pdf),
        Case("png_batch_to_jpg", "images", f"12 PNG files to JPEG ({size} each)", batch, batch_tools, batch_check(png),
             "Each tool gets all files in one command."),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "imagemagick", "libvips", "pillow", "filee", "rustyfiles"])
