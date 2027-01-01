import pathlib
import sys

import numpy
import tifffile


def samples(height, width, channels, modulus, dtype):
    count = height * width * (channels or 1)
    values = (numpy.arange(count) * 7 % modulus).astype(dtype)
    return values.reshape((height, width, channels) if channels else (height, width))


def lossless(**extra):
    return {"compression": "jpeg", "compressionargs": {"lossless": True, **extra}}


def main(out):
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    grey = samples(32, 31, None, 251, "u1")
    rgb = samples(20, 17, 3, 251, "u1")
    wide = samples(18, 13, 3, 4096, "u2")
    ink = samples(20, 17, 4, 251, "u1")
    ramp = numpy.stack([numpy.arange(256) * 256] * 3).astype("u2")
    files = {
        "rgb8.tif": [(rgb, {"photometric": "rgb", **lossless()})],
        "rgb8_tiled.tif": [(samples(32, 48, 3, 251, "u1"), {"photometric": "rgb", "tile": (16, 16), **lossless()})],
        "rgb8_planar.tif": [(numpy.moveaxis(rgb, 2, 0), {"photometric": "rgb", "planarconfig": "separate", **lossless()})],
        "ycbcr8_planar.tif": [(numpy.moveaxis(rgb, 2, 0), {"photometric": "ycbcr", "planarconfig": "separate", **lossless()})],
        "cmyk8.tif": [(ink, {"photometric": "separated", **lossless()})],
        "cmyk8_uncompressed.tif": [(ink, {"photometric": "separated"})],
        "palette8.tif": [(rgb[..., 0], {"photometric": "palette", "colormap": ramp, **lossless()})],
        "rgb12.tif": [(wide, {"photometric": "rgb", **lossless(bitspersample=12)})],
        "grey12_strips.tif": [(samples(30, 29, None, 4096, "u2"), {"photometric": "minisblack", "rowsperstrip": 8, **lossless(bitspersample=12)})],
        "grey16.tif": [(samples(20, 19, None, 65521, "u2"), {"photometric": "minisblack", **lossless()})],
        "grey8_big_endian.tif": [(grey, {"photometric": "minisblack", "byteorder": ">", **lossless()})],
        "grey8_bigtiff.tif": [(grey, {"photometric": "minisblack", "bigtiff": True, **lossless()})],
        "second_page.tif": [
            (samples(16, 15, None, 251, "u1"), {"photometric": "minisblack", **lossless()}),
            (rgb, {"photometric": "rgb", **lossless()}),
        ],
        "predictors.tif": [
            (samples(25, 23, None, 251, "u1"), {"photometric": "minisblack", **lossless(predictor=predictor)})
            for predictor in range(1, 8)
        ],
    }
    for name, pages in files.items():
        with tifffile.TiffWriter(out / name, bigtiff=pages[0][1].pop("bigtiff", False), byteorder=pages[0][1].pop("byteorder", "<")) as writer:
            for data, options in pages:
                writer.write(data, **options)
        with tifffile.TiffFile(out / name) as written:
            for page, (data, _) in zip(written.pages, pages, strict=True):
                assert numpy.array_equal(page.asarray(), data), name


if __name__ == "__main__":
    main(sys.argv[1])
