import os
import subprocess
from pathlib import Path

from harness import Plan, first_line

MAGICK = "/usr/bin/convert"
VIPS = "/usr/bin/vips"
FFMPEG = os.environ.get("COMPARE_FFMPEG", "/usr/local/bin/ffmpeg")
PANDOC = "/opt/bench/pandoc"
SOFFICE = "/opt/bench/lo/opt/libreoffice26.8/program/soffice"
SEVENZIP = "/opt/bench/7zip/7zz"
FLAC = "/opt/bench/flac/bin/flac"
PYSUBS2 = "/opt/bench/img-venv/bin/pysubs2"
IMAGE_PYTHON = "/opt/bench/img-venv/bin/python"
DUCKDB = "/usr/local/bin/duckdb"


def generate(path, builder):
    if not path.exists():
        staging = path.with_name("staging-" + path.name)
        builder(staging)
        staging.replace(path)
    return path


def call(*argv):
    subprocess.run([str(part) for part in argv], check=True, stdin=subprocess.DEVNULL, capture_output=True)


def iqleb(paths, suffix, *extra):
    def plan(inputs, out):
        output = out / f"result.{suffix}"
        return Plan([paths["iqleb"], "convert", inputs[0], "-o", output, *extra], output)

    return plan


def filee(paths, target, suffix=None):
    def plan(inputs, out):
        output = out / f"{inputs[0].name.split('.')[0]}.{suffix or target}"
        argv = [paths["filee"], "convert", inputs[0], "--to", target, "-o", out, "--overwrite", "--quiet"]
        return Plan(argv, output)

    return plan


def rustyfiles(paths, target, suffix=None):
    def plan(inputs, out):
        output = inputs[0].parent / f"{inputs[0].name.split('.')[0]}.{suffix or target}"
        home = out / "home"
        home.mkdir()
        argv = [paths["rustyfiles"], "convert", inputs[0], "--to", target]
        return Plan(argv, output, env={"HOME": str(home), "DISPLAY": "", "WAYLAND_DISPLAY": ""})

    return plan


def command(suffix, builder, env=None, stdout=False):
    def plan(inputs, out):
        output = out / f"result.{suffix}"
        return Plan(builder(inputs[0], output), output, output if stdout else None, dict(env or {}))

    return plan


def python(paths, code, suffix, interpreter=None):
    def builder(source, output):
        return [interpreter or paths["bench_python"], "-I", "-c", code, source, output]

    return command(suffix, builder)


def pandoc(suffix, *extra):
    return command(suffix, lambda source, output: [PANDOC, source, "-o", output, *extra])


def libreoffice(target, suffix, *extra):
    def plan(inputs, out):
        output = out / f"{inputs[0].name.split('.')[0]}.{suffix}"
        profile = out.parent.parent / "lo-profile"
        argv = [
            SOFFICE,
            f"-env:UserInstallation=file://{profile}",
            "--headless",
            *extra,
            "--convert-to",
            target,
            "--outdir",
            out,
            inputs[0],
        ]
        return Plan(argv, output)

    return plan


def ffmpeg(suffix, *extra):
    return command(
        suffix,
        lambda source, output: [FFMPEG, "-nostdin", "-loglevel", "error", "-y", "-i", source, *extra, output],
    )


def common_versions(paths, names):
    probes = {
        "iqleb": [paths["iqleb"], "--version"],
        "filee": [paths["filee"], "--version"],
        "duckdb": [DUCKDB, "--version"],
        "imagemagick": [MAGICK, "--version"],
        "libvips": [VIPS, "--version"],
        "ffmpeg": [FFMPEG, "-version"],
        "pandoc": [PANDOC, "--version"],
        "libreoffice": [SOFFICE, "--version"],
        "7zip": [SEVENZIP, "i"],
        "flac": [FLAC, "--version"],
        "sox": ["/usr/bin/sox", "--version"],
        "pdftotext": ["/usr/bin/pdftotext", "-v"],
        "assimp": ["/usr/bin/assimp", "version"],
        "ssconvert": ["/usr/bin/ssconvert", "--version"],
        "ogr2ogr": ["/usr/bin/ogr2ogr", "--version"],
        "qsv": ["/usr/local/bin/qsv", "--version"],
        "miller": ["/usr/local/bin/mlr", "--version"],
    }
    modules = {
        "polars": (paths["bench_python"], "polars"),
        "pandas": (paths["bench_python"], "pandas"),
        "pyarrow": (paths["bench_python"], "pyarrow"),
        "calamine": (paths["bench_python"], "python-calamine"),
        "msgpack": (paths["bench_python"], "msgpack"),
        "pyreadstat": (paths["bench_python"], "pyreadstat"),
        "pillow": (IMAGE_PYTHON, "pillow"),
        "fonttools": (IMAGE_PYTHON, "fonttools"),
        "pysubs2": (IMAGE_PYTHON, "pysubs2"),
    }
    versions = {}
    for name in names:
        if name == "rustyfiles":
            versions[name] = "v1.3.5 (f64254b), built from source for Linux"
        elif name in modules:
            interpreter, package = modules[name]
            code = f"import importlib.metadata as m; print(m.version('{package}'))"
            versions[name] = first_line([interpreter, "-c", code])
        else:
            versions[name] = first_line(probes[name])
    return versions
