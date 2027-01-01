import argparse
import hashlib
import io
import pathlib
import subprocess
import sys
import tempfile
import unicodedata

from PIL import Image
from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.enum.shapes import MSO_SHAPE
from pptx.shapes.group import GroupShape
from pptx.util import Emu, Inches, Pt

LINK = "https://example.org/orchard?row=A&year=2026"
TEXT = (
    (
        "Harvest of the north field",
        "Apples: 1204 crates",
        "Cox 731",
        "Pears 473 crates",
    ),
    (
        "Yield by row",
        "Row",
        "Trees",
        "Kilograms",
        "A",
        "12",
        "340.5",
        "B",
        "9",
        "-0.75",
        "Total",
        "21",
        "Orchard records",
    ),
    ("تفاح 25 صندوق", "Left gate", "Right gate"),
)
BLUE = (10, 120, 200)
HEADER = (79, 129, 189)
GREEN = (34, 136, 68)
RESULTS = []


def check(name, got, want):
    ok = got == want
    label = "ok" if ok else "DIFFERENT"
    RESULTS.append(label)
    print(f"{label}: {name}" + ("" if ok else f": got {got!r}, want {want!r}"))


def run(*command):
    done = subprocess.run(
        [str(part) for part in command],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=300,
    )
    if done.returncode:
        raise RuntimeError(f"{command}: exit {done.returncode}: {done.stderr}")
    return done.stdout + done.stderr


def office(source, kind, folder):
    run("soffice", "--headless", "--convert-to", kind, "--outdir", folder, source)
    return folder / f"{source.stem}.{kind}"


def picture():
    data = io.BytesIO()
    Image.new("RGB", (40, 20), BLUE).save(data, "PNG")
    return data.getvalue()


def build(path):
    deck = Presentation()
    deck.core_properties.title = "Orchard survey"
    deck.core_properties.author = "Invented Author"
    deck.core_properties.last_modified_by = "Second Editor"
    slide = deck.slides.add_slide(deck.slide_layouts[1])
    slide.shapes.title.text = TEXT[0][0]
    frame = slide.placeholders[1].text_frame
    frame.text = TEXT[0][1]
    second = frame.add_paragraph()
    second.level = 1
    second.text = TEXT[0][2]
    third = frame.add_paragraph()
    for text, bold, italic in (("Pears ", None, None), ("473", True, None), (" crates", None, True)):
        part = third.add_run()
        part.text = text
        part.font.bold = bold
        part.font.italic = italic
    part.font.color.rgb = RGBColor(0xC0, 0x10, 0x20)
    slide.notes_slide.notes_text_frame.text = "Remember the frost of 9 April"
    slide = deck.slides.add_slide(deck.slide_layouts[5])
    slide.shapes.title.text = TEXT[1][0]
    table = slide.shapes.add_table(4, 3, Inches(1), Inches(2), Inches(6), Inches(2)).table
    rows = (("Row", "Trees", "Kilograms"), ("A", "12", "340.5"), ("B", "9", "-0.75"), ("Total", "21", ""))
    for y, row in enumerate(rows):
        for x, value in enumerate(row):
            table.cell(y, x).text = value
    table.cell(3, 1).merge(table.cell(3, 2))
    slide.shapes.add_picture(io.BytesIO(picture()), Inches(1), Inches(5), Inches(2), Inches(1))
    box = slide.shapes.add_textbox(Inches(4), Inches(5), Inches(4), Inches(1))
    part = box.text_frame.paragraphs[0].add_run()
    part.text = "Orchard records"
    part.hyperlink.address = LINK
    part.font.size = Pt(14)
    slide = deck.slides.add_slide(deck.slide_layouts[6])
    slide._element.set("show", "0")
    shape = slide.shapes.add_shape(
        MSO_SHAPE.ROUNDED_RECTANGLE, Emu(914400), Emu(914400), Emu(2743200), Emu(914400)
    )
    shape.text = TEXT[2][0]
    shape.rotation = 15
    shape.fill.solid()
    shape.fill.fore_color.rgb = RGBColor(*GREEN)
    group = slide.shapes.add_group_shape()
    for index, name in enumerate(TEXT[2][1:]):
        oval = group.shapes.add_shape(
            MSO_SHAPE.OVAL, Emu(914400 + index * 2286000), Emu(3657600), Emu(1828800), Emu(914400)
        )
        oval.text = name
    deck.save(path)


def words(text):
    return sorted(text.split())


def walk(shapes):
    for shape in shapes:
        yield shape
        if isinstance(shape, GroupShape):
            yield from walk(shape.shapes)


def values(path):
    deck = Presentation(path)
    found = {
        "size": (deck.slide_width, deck.slide_height),
        "title": deck.core_properties.title,
        "author": deck.core_properties.author,
        "hidden": [n for n, s in enumerate(deck.slides, 1) if s._element.get("show") == "0"],
        "text": [],
        "runs": set(),
        "links": [],
        "tables": [],
        "spans": [],
        "pictures": [],
        "frames": {},
    }
    for slide in deck.slides:
        texts = []
        for shape in walk(slide.shapes):
            label = shape.text_frame.text if shape.has_text_frame else type(shape).__name__
            box = (shape.left, shape.top, shape.width, shape.height, round(shape.rotation))
            found["frames"][f"{len(found['text']) + 1}: {label}"] = box
            paragraphs = []
            if shape.has_text_frame:
                paragraphs = shape.text_frame.paragraphs
            if getattr(shape, "has_table", False) and shape.has_table:
                cells = [[cell for cell in row.cells] for row in shape.table.rows]
                found["tables"].append([[cell.text for cell in row] for row in cells])
                found["spans"] += [
                    (y, x, cell.span_width, cell.span_height)
                    for y, row in enumerate(cells)
                    for x, cell in enumerate(row)
                    if cell.is_merge_origin
                ]
                paragraphs = [p for row in cells for cell in row for p in cell.text_frame.paragraphs]
            if shape.shape_type == 13:
                found["pictures"].append(hashlib.sha256(shape.image.blob).hexdigest())
            for paragraph in paragraphs:
                text = "".join(run.text for run in paragraph.runs)
                if text:
                    texts.append(text)
                for part in paragraph.runs:
                    color = part.font.color
                    rgb = str(color.rgb) if color.type == 1 else "000000"
                    if part.text in ("473", " crates"):
                        found["runs"].add((part.text, bool(part.font.bold), bool(part.font.italic), rgb))
                    if part.hyperlink.address:
                        found["links"].append((part.text, part.hyperlink.address))
        found["text"].append(texts)
    return found


def pdf_pages(path):
    pages = run("pdftotext", "-layout", path, "-").split("\f")[:-1]
    return [
        "".join(c for c in page if c not in "\u202a\u202b\u202c\u200e\u200f•–")
        for page in pages
    ]


def letters(text):
    return sorted(c for c in unicodedata.normalize("NFKC", text) if not c.isspace())


def at(path, x, y):
    image = Image.open(path).convert("RGB")
    return image.getpixel((x * image.width // 720, y * image.height // 540))


def pdf_values(name, path, folder):
    pages = pdf_pages(path)
    check(f"{name}: pages", len(pages), 3)
    for index, page in enumerate(pages[:2]):
        check(f"{name}: words of slide {index + 1}", words(page), words(" ".join(TEXT[index])))
    check(f"{name}: characters of the hidden slide", letters(pages[2]), letters("".join(TEXT[2])))
    info = dict(line.split(":", 1) for line in run("pdfinfo", path).splitlines() if ":" in line)
    check(f"{name}: page size", info["Page size"].strip(), "720 x 540 pts")
    check(f"{name}: title", info["Title"].strip(), "Orchard survey")
    check(f"{name}: link", LINK in run("pdfinfo", "-url", path), True)
    prefix = folder / f"{name}-image"
    run("pdfimages", "-png", path, prefix)
    images = [Image.open(p).convert("RGB") for p in sorted(folder.glob(f"{name}-image-*.png"))]
    check(f"{name}: picture pixels", [(i.size, i.getcolors()) for i in images], [((40, 20), [(800, BLUE)])])
    run("pdftoppm", "-r", "72", "-png", path, folder / f"{name}-page")
    table = Image.open(folder / f"{name}-page-2.png").convert("RGB")
    check(f"{name}: header cell fill", table.getpixel((205, 147)), HEADER)
    shape = Image.open(folder / f"{name}-page-3.png").convert("RGB")
    check(f"{name}: shape fill", shape.getpixel((130, 100)), GREEN)
    return info["Author"].strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("iqleb", type=pathlib.Path)
    iqleb = parser.parse_args().iqleb.resolve()
    with tempfile.TemporaryDirectory() as temporary:
        folder = pathlib.Path(temporary)
        made = folder / "python.pptx"
        build(made)
        odp = office(made, "odp", folder)
        odp = odp.rename(folder / "office.odp")
        (folder / "back").mkdir()
        again = office(odp, "pptx", folder / "back")
        want = values(made)
        for name, source in (("python-pptx", made), ("office-pptx", again), ("office-odp", odp)):
            pdf = folder / f"{name}.pdf"
            run(iqleb, "convert", source, "--to", "pdf", "-o", pdf)
            author = pdf_values(name, pdf, folder)
            check(f"{name}: author", author, "Invented Author")
            images = folder / f"{name}-png"
            images.mkdir()
            log = run(iqleb, "convert", source, "--to", "png", "--page", "all", "--output-dir", images)
            pictures = list(images.glob("*.png"))
            pictures.sort()
            check(f"{name}: PNG slides", len(pictures), 3)
            check(f"{name}: PNG header cell fill", at(pictures[1], 205, 147), HEADER)
            check(f"{name}: PNG picture fill", at(pictures[1], 144, 396), BLUE)
            check(f"{name}: PNG shape fill", at(pictures[2], 250, 130), GREEN)
            check(f"{name}: PNG notes the speaker notes", "speaker notes" in log, True)

        written = folder / "written.pptx"
        log = run(iqleb, "convert", odp, "--to", "pptx", "-o", written)
        check("odp to pptx: notes the speaker notes", "Not written to the PPTX: speaker notes" in log, True)
        got = values(written)
        for key in ("size", "title", "hidden", "links", "tables", "spans", "pictures", "runs"):
            check(f"odp to pptx: python-pptx {key}", got[key], want[key])
        check("odp to pptx: python-pptx author", got["author"], want["author"])
        check("odp to pptx: python-pptx text", got["text"], want["text"])
        reference = values(again)["frames"]
        check("odp to pptx: shapes", sorted(got["frames"]), sorted(reference))
        moved = {
            label: (box, reference[label])
            for label, box in got["frames"].items()
            if label in reference and any(abs(x - y) > 2000 for x, y in zip(box, reference[label]))
        }
        check("odp to pptx: position, size and rotation of every shape", moved, {})
        reread = office(written, "pdf", folder)
        pages = pdf_pages(reread)
        check("odp to pptx: LibreOffice slides shown", len(pages), 2)
        for index, page in enumerate(pages):
            check(f"odp to pptx: LibreOffice words of slide {index + 1}", words(page), words(" ".join(TEXT[index])))
        run("pdftoppm", "-r", "72", "-png", reread, folder / "reread")
        table = Image.open(folder / "reread-2.png").convert("RGB")
        check("odp to pptx: LibreOffice header cell fill", table.getpixel((205, 147)), HEADER)

        source = office(odp, "pdf", folder)
        slides = folder / "frompdf.pptx"
        run(iqleb, "convert", source, "--to", "pptx", "-o", slides)
        got = values(slides)
        check("pdf to pptx: python-pptx slides", len(got["text"]), 2)
        for index, texts in enumerate(got["text"]):
            joined = " ".join(texts).replace("•", "").replace("–", "")
            check(f"pdf to pptx: python-pptx words of slide {index + 1}", words(joined), words(" ".join(TEXT[index])))
        check("pdf to pptx: python-pptx table", got["tables"], want["tables"])
        check("pdf to pptx: python-pptx runs", got["runs"], want["runs"])
        reread = office(slides, "pdf", folder)
        pages = pdf_pages(reread)
        check("pdf to pptx: LibreOffice slides", len(pages), 2)
        for index, page in enumerate(pages):
            check(f"pdf to pptx: LibreOffice words of slide {index + 1}", words(page), words(" ".join(TEXT[index])))

    bad = RESULTS.count("DIFFERENT")
    print(f"{len(RESULTS)} checks, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
