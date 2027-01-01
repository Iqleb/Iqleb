from __future__ import annotations

import importlib.util
import io
import os
import re
import shutil
import subprocess
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Callable, Iterator

from . import FAMILIES, Member, derive

PINNED = datetime(2000, 1, 1)
WORDS = ("alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet", "kilo", "lima")
SOFFICE_TIMEOUT_SECONDS = 300
WRITER_PDF = "pdf:writer_pdf_Export"
UNTAGGED_PDF = 'pdf:writer_pdf_Export:{"UseTaggedPDF":{"type":"boolean","value":"false"}}'
CALC_PDF = "pdf:calc_pdf_Export"
SPREADSHEET_TARGETS = ("ods", "xlsx")
CHROMIUM_NAMES = ("chromium", "chromium-browser", "google-chrome")
CHROMIUM_TIMEOUT_SECONDS = 120
KERNED = "AVATAR Wavy Toyota LTA"


def csv_text(rng, rows: int) -> str:
    lines = ["id,price,name,day,v1,v2,v3,v4,v5,v6"]
    for row in range(1, rows + 1):
        values = ",".join(str(rng.randrange(100000)) for _ in range(6))
        lines.append(f"{row},{row * 1.37:.3f},name_{rng.randrange(9973)},2021-03-04,{values}")
    return "\n".join(lines) + "\n"


def sentence(rng, words: int = 12) -> str:
    return " ".join(rng.choices(WORDS, k=words)).capitalize() + "."


def paragraphs(rng, count: int) -> list[str]:
    return [sentence(rng, rng.randint(8, 40)) for _ in range(count)]


def table_rows(rng, count: int, columns: int = 4) -> list[list[str]]:
    return [[rng.choice(WORDS) if column == 0 else str(rng.randrange(10000)) for column in range(columns)] for _ in range(count)]


def soffice_available() -> bool:
    return shutil.which("soffice") is not None


def soffice_convert(source: bytes, name: str, target: str) -> bytes:
    with tempfile.TemporaryDirectory(prefix="iqleb-soffice-") as scratch:
        root = Path(scratch)
        (root / "in").mkdir()
        (root / "out").mkdir()
        (root / "in" / name).write_bytes(source)
        subprocess.run(
            [
                "soffice",
                f"-env:UserInstallation=file://{root / 'profile'}",
                "--headless",
                "--convert-to",
                target,
                "--outdir",
                str(root / "out"),
                str(root / "in" / name),
            ],
            check=True,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=SOFFICE_TIMEOUT_SECONDS,
        )
        (produced,) = (root / "out").iterdir()
        return produced.read_bytes()


def libreoffice_calc(rows: int, target: str) -> Callable:
    def build(rng) -> bytes:
        return soffice_convert(csv_text(rng, rows).encode(), "sheet.csv", target)

    if target in SPREADSHEET_TARGETS:
        build.values = lambda rng: csv_text(rng, rows).encode()
    return build


WESTERN_NAMES = ("José Müller", "Zoë Brontë", "François", "São Paulo", "Zürich", "Ana Peña", "Ærø", "Göteborg")
ARABIC_NAMES = ("محمد العلي", "القاهرة", "الرياض", "خالد", "فاطمة الزهراء", "بيروت", "الدار البيضاء")


def libreoffice_csv(rows: int, names: tuple[str, ...], charset: int) -> Callable:
    def build(rng) -> bytes:
        lines = ["id,name,amount"] + [f"{row},{rng.choice(names)},{row * 1.25:.2f}" for row in range(1, rows + 1)]
        source = ("\ufeff" + "\n".join(lines) + "\n").encode()
        return soffice_convert(source, "sheet.csv", f"csv:Text - txt - csv (StarCalc):44,34,{charset}")

    return build


def libreoffice_text(names: tuple[str, ...], charset: str) -> Callable:
    def build(rng) -> bytes:
        text = "\n\n".join(" ".join(rng.choices(names, k=rng.randint(4, 12))) for _ in range(20)) + "\n"
        return soffice_convert(text.encode(), "page.txt", f"txt:Text (encoded):{charset},LF,,,")

    return build


def libreoffice_writer(count: int, target: str) -> Callable:
    def build(rng) -> bytes:
        text = "\n\n".join(paragraphs(rng, count)) + "\n"
        return soffice_convert(text.encode(), "page.txt", target)

    return build


def arrow_ipc(codec: str | None, rows: int, batches: int) -> Callable:
    def build(rng) -> bytes:
        import numpy as np
        import pyarrow as pa
        import pyarrow.ipc as ipc

        step = rng.randint(1, 7)
        sink = io.BytesIO()
        options = ipc.IpcWriteOptions(compression=codec)
        schema = pa.schema([("id", pa.int64()), ("v", pa.int64())])
        with ipc.new_file(sink, schema, options=options) as writer:
            for _ in range(batches):
                ids = np.arange(rows, dtype=np.int64)
                writer.write_batch(pa.record_batch([pa.array(ids), pa.array(ids % 251 * step)], schema=schema))
        return sink.getvalue()

    return build


def parquet(codec: str, rows: int) -> Callable:
    def build(rng) -> bytes:
        import numpy as np
        import pyarrow as pa
        import pyarrow.parquet as pq

        names = [f"name_{rng.randrange(9973)}" for _ in range(997)]
        table = pa.table(
            {
                "id": pa.array(np.arange(rows, dtype=np.int64)),
                "price": pa.array(np.arange(rows, dtype=np.float64) * 1.37),
                "name": pa.array([names[row % 997] for row in range(rows)]),
                "v1": pa.array(np.arange(rows, dtype=np.int32) % 1000),
            }
        )
        sink = io.BytesIO()
        pq.write_table(table, sink, compression=codec, data_page_version="2.0")
        return sink.getvalue()

    return build


def reportlab_pdf(lines: int, table: int) -> Callable:
    def build(rng) -> bytes:
        from reportlab.lib.pagesizes import A4
        from reportlab.platypus import Paragraph, SimpleDocTemplate, Spacer, Table
        from reportlab.lib.styles import getSampleStyleSheet

        styles = getSampleStyleSheet()
        story = [Paragraph(sentence(rng, 6), styles["Heading1"])]
        if table:
            story += [Table([["name", "a", "b", "c"], *table_rows(rng, table)]), Spacer(1, 12)]
        story += [Paragraph(text, styles["Normal"]) for text in paragraphs(rng, lines)]
        sink = io.BytesIO()
        SimpleDocTemplate(sink, pagesize=A4, invariant=1).build(story)
        return sink.getvalue()

    return build


def fpdf_pdf(lines: int, table: int) -> Callable:
    def build(rng) -> bytes:
        from fpdf import FPDF

        pdf = FPDF()
        pdf.set_creation_date(PINNED)
        pdf.add_page()
        pdf.set_font("Helvetica", size=12)
        pdf.cell(text=sentence(rng, 6), new_x="LMARGIN", new_y="NEXT")
        if table:
            with pdf.table() as grid:
                for row in [["name", "a", "b", "c"], *table_rows(rng, table)]:
                    grid.row(row)
        for text in paragraphs(rng, lines):
            pdf.multi_cell(0, 6, text, new_x="LMARGIN", new_y="NEXT")
        return bytes(pdf.output())

    return build


def weasyprint_pdf(lines: int, table: int) -> Callable:
    def build(rng) -> bytes:
        from weasyprint import HTML

        grid = ""
        if table:
            body = "".join("<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in table_rows(rng, table))
            grid = f"<table><tr><th>name</th><th>a</th><th>b</th><th>c</th></tr>{body}</table>"
        text = "".join(f"<p>{line}</p>" for line in paragraphs(rng, lines))
        page = (
            '<html><head><meta charset="utf-8"><title>mockdata</title>'
            '<meta name="dcterms.created" content="2000-01-01T00:00:00+00:00">'
            '<meta name="dcterms.modified" content="2000-01-01T00:00:00+00:00">'
            f"</head><body><h1>{sentence(rng, 6)}</h1>{grid}{text}</body></html>"
        )
        return HTML(string=page).write_pdf()

    return build


def chromium_binary() -> str | None:
    return next(filter(None, map(shutil.which, CHROMIUM_NAMES)), None)


def chromium_pdf(lines: int, table: int) -> Callable:
    def build(rng) -> bytes:
        rows = [["name", "a", "b", "c"], *table_rows(rng, table)]
        grid = "<table>" + "".join("<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in rows) + "</table>"
        text = "".join(f"<p>{line}</p>" for line in [KERNED, *paragraphs(rng, lines)])
        page = (
            '<html><head><meta charset="utf-8"><title>mockdata</title><style>'
            "body{font-family:serif;font-kerning:normal}table{border-collapse:collapse}td{border:1px solid #000;padding:2px 6px}"
            f"</style></head><body><h1>{sentence(rng, 6)}</h1>{text}{grid if table else ''}</body></html>"
        )
        with tempfile.TemporaryDirectory(prefix="iqleb-chromium-") as scratch:
            root = Path(scratch)
            (root / "page.html").write_text(page, encoding="utf-8")
            subprocess.run(
                [
                    chromium_binary(),
                    "--headless",
                    "--no-sandbox",
                    "--disable-gpu",
                    f"--user-data-dir={root / 'profile'}",
                    "--no-pdf-header-footer",
                    f"--print-to-pdf={root / 'page.pdf'}",
                    (root / "page.html").as_uri(),
                ],
                check=True,
                env={**os.environ, "TZ": "UTC"},
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=CHROMIUM_TIMEOUT_SECONDS,
            )
            return re.sub(rb"D:\d{14}", b"D:20000101000000", (root / "page.pdf").read_bytes())

    return build


def gradient(width: int, height: int):
    import numpy as np

    return np.add.outer(np.arange(height) % 251, np.arange(width) % 241).astype(np.uint8)


def tiff_strips(width: int, height: int, bits: int, rows_per_strip: int) -> Callable:
    def build(rng) -> bytes:
        import numpy as np
        import tifffile

        base = gradient(width, height)
        pixels = np.stack([base, base[::-1], base], -1)
        if bits == 16:
            pixels = pixels.astype(np.uint16) * 257
        sink = io.BytesIO()
        tifffile.imwrite(sink, pixels, photometric="rgb", rowsperstrip=rows_per_strip or height)
        return sink.getvalue()

    return build


def tiff_lossless_jpeg(channels: int, bits: int, tile: tuple[int, int] | None = None) -> Callable:
    def build(rng) -> bytes:
        import numpy as np
        import tifffile

        base = gradient(64, 48)
        pixels = np.stack([base, base[::-1], base], -1) if channels == 3 else base
        if bits == 12:
            pixels = pixels.astype(np.uint16) * 8
        sink = io.BytesIO()
        tifffile.imwrite(
            sink,
            pixels,
            photometric="rgb" if channels == 3 else "minisblack",
            tile=tile,
            compression="jpeg",
            compressionargs={"lossless": True},
        )
        return sink.getvalue()

    return build


def pillow(fmt: str, width: int, height: int, mode: str = "RGB", **options) -> Callable:
    def build(rng) -> bytes:
        import numpy as np
        from PIL import Image

        base = gradient(width, height)
        if mode == "RGB":
            image = Image.fromarray(np.stack([base, base[::-1], base], -1), "RGB")
        else:
            image = Image.fromarray(base, "L").convert(mode)
        sink = io.BytesIO()
        image.save(sink, format=fmt, **options)
        return sink.getvalue()

    return build


class Pair:
    def __init__(self, name: str, producer: str, extension: str, build: Callable):
        self.name = name
        self.producer = producer
        self.extension = extension
        self.build = build


PAIRS = [
    Pair("libreoffice-ods-small", "libreoffice", "ods", libreoffice_calc(100, "ods")),
    Pair("libreoffice-ods-large", "libreoffice", "ods", libreoffice_calc(50_000, "ods")),
    Pair("libreoffice-xlsx-small", "libreoffice", "xlsx", libreoffice_calc(100, "xlsx")),
    Pair("libreoffice-xlsx-large", "libreoffice", "xlsx", libreoffice_calc(50_000, "xlsx")),
    Pair("libreoffice-csv-windows-1252-small", "libreoffice", "csv", libreoffice_csv(100, WESTERN_NAMES, 1)),
    Pair("libreoffice-csv-windows-1256-small", "libreoffice", "csv", libreoffice_csv(100, ARABIC_NAMES, 38)),
    Pair("libreoffice-txt-windows-1252-small", "libreoffice", "txt", libreoffice_text(WESTERN_NAMES, "MS_1252")),
    Pair("libreoffice-txt-windows-1256-small", "libreoffice", "txt", libreoffice_text(ARABIC_NAMES, "MS_1256")),
    Pair("libreoffice-docx-small", "libreoffice", "docx", libreoffice_writer(5, "docx")),
    Pair("libreoffice-docx-large", "libreoffice", "docx", libreoffice_writer(400, "docx")),
    Pair("libreoffice-pdf-tagged-small", "libreoffice", "pdf", libreoffice_writer(5, WRITER_PDF)),
    Pair("libreoffice-pdf-tagged-large", "libreoffice", "pdf", libreoffice_writer(400, WRITER_PDF)),
    Pair("libreoffice-pdf-untagged-small", "libreoffice", "pdf", libreoffice_writer(5, UNTAGGED_PDF)),
    Pair("libreoffice-pdf-calc-small", "libreoffice", "pdf", libreoffice_calc(40, CALC_PDF)),
    Pair("pyarrow-arrow-zstd-small", "pyarrow", "arrow", arrow_ipc("zstd", 1_000, 3)),
    Pair("pyarrow-arrow-zstd-large", "pyarrow", "arrow", arrow_ipc("zstd", 40_000_000, 1)),
    Pair("pyarrow-arrow-lz4-small", "pyarrow", "arrow", arrow_ipc("lz4", 1_000, 3)),
    Pair("pyarrow-arrow-lz4-large", "pyarrow", "arrow", arrow_ipc("lz4", 40_000_000, 1)),
    Pair("pyarrow-arrow-plain-small", "pyarrow", "arrow", arrow_ipc(None, 1_000, 3)),
    Pair("pyarrow-parquet-snappy-small", "pyarrow", "parquet", parquet("snappy", 1_000)),
    Pair("pyarrow-parquet-snappy-large", "pyarrow", "parquet", parquet("snappy", 500_000)),
    Pair("pyarrow-parquet-zstd-small", "pyarrow", "parquet", parquet("zstd", 1_000)),
    Pair("pyarrow-parquet-zstd-large", "pyarrow", "parquet", parquet("zstd", 500_000)),
    Pair("reportlab-pdf-text-small", "reportlab", "pdf", reportlab_pdf(5, 0)),
    Pair("reportlab-pdf-text-large", "reportlab", "pdf", reportlab_pdf(400, 0)),
    Pair("reportlab-pdf-table-small", "reportlab", "pdf", reportlab_pdf(1, 8)),
    Pair("fpdf2-pdf-text-small", "fpdf2", "pdf", fpdf_pdf(5, 0)),
    Pair("fpdf2-pdf-text-large", "fpdf2", "pdf", fpdf_pdf(400, 0)),
    Pair("fpdf2-pdf-table-small", "fpdf2", "pdf", fpdf_pdf(1, 8)),
    Pair("weasyprint-pdf-text-small", "weasyprint", "pdf", weasyprint_pdf(5, 0)),
    Pair("weasyprint-pdf-text-large", "weasyprint", "pdf", weasyprint_pdf(400, 0)),
    Pair("weasyprint-pdf-table-small", "weasyprint", "pdf", weasyprint_pdf(1, 8)),
    Pair("chromium-pdf-table-small", "chromium", "pdf", chromium_pdf(5, 8)),
    Pair("chromium-pdf-table-large", "chromium", "pdf", chromium_pdf(400, 200)),
    Pair("pillow-png-small", "pillow", "png", pillow("PNG", 64, 48)),
    Pair("pillow-jpeg-small", "pillow", "jpg", pillow("JPEG", 64, 48)),
    Pair("pillow-gif-small", "pillow", "gif", pillow("GIF", 64, 48, "P")),
    Pair("pillow-gif-large", "pillow", "gif", pillow("GIF", 8000, 6000, "P")),
    Pair("pillow-tiff-small", "pillow", "tif", pillow("TIFF", 64, 48, compression="raw")),
    Pair("tifffile-tiff-small", "tifffile", "tif", tiff_strips(64, 48, 8, 0)),
    Pair("tifffile-tiff-strips-large", "tifffile", "tif", tiff_strips(7360, 4912, 16, 16)),
    Pair("tifffile-tiff-one-strip-30mp-16bit", "tifffile", "tif", tiff_strips(5500, 5500, 16, 0)),
    Pair("tifffile-tiff-one-strip-64mp-8bit", "tifffile", "tif", tiff_strips(8000, 8000, 8, 0)),
    Pair("tifffile-tiff-ljpeg-grey-small", "tifffile", "tif", tiff_lossless_jpeg(1, 8)),
    Pair("tifffile-tiff-ljpeg-rgb-small", "tifffile", "tif", tiff_lossless_jpeg(3, 8)),
    Pair("tifffile-tiff-ljpeg-rgb-tiled-small", "tifffile", "tif", tiff_lossless_jpeg(3, 8, (16, 16))),
    Pair("tifffile-tiff-ljpeg-rgb-12bit-small", "tifffile", "tif", tiff_lossless_jpeg(3, 12)),
]

MODULES = {
    "pyarrow": "pyarrow",
    "reportlab": "reportlab",
    "fpdf2": "fpdf",
    "weasyprint": "weasyprint",
    "pillow": "PIL",
    "tifffile": "tifffile imagecodecs",
}


def installed(producer: str) -> bool:
    if producer == "libreoffice":
        return soffice_available()
    if producer == "chromium":
        return chromium_binary() is not None
    return all(importlib.util.find_spec(module) is not None for module in MODULES[producer].split())


@FAMILIES.register("producers")
def producers(seed: int, count: int) -> Iterator[Member]:
    only = os.environ.get("IQLEB_PRODUCERS")
    ready = [pair for pair in PAIRS if installed(pair.producer) and only in (None, pair.producer)]
    for pair in ready[:count]:
        yield f"{pair.name}.{pair.extension}", pair.build(derive(seed, "producers", pair.name))
        values = getattr(pair.build, "values", None)
        if values:
            yield f"{pair.name}.values.csv", values(derive(seed, "producers", pair.name))
