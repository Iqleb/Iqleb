import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import pdfplumber
import pypdfium2
from PIL import Image

ROOT = Path(__file__).resolve().parent
FIXTURES = ROOT.parent / "pptx"
WIDTH = 640
DPI = 96

decks = sorted(ROOT.glob("decks/*.pptx")) + sorted(FIXTURES.glob("*.pptx")) + sorted(FIXTURES.glob("*.ppsx"))
UNSUPPORTED = {"unsupported-chart"}

work = Path(tempfile.mkdtemp(prefix="deck-render-"))
convert = [
    "soffice", "--headless", "--norestore",
    f"-env:UserInstallation=file://{work}/profile",
    "--convert-to", 'pdf:impress_pdf_Export:{"ExportHiddenSlides":{"type":"boolean","value":"true"}}',
    "--outdir", str(work / "pdf"),
]
subprocess.run(convert + [str(deck) for deck in decks], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

references = ROOT / "references"
if references.exists():
    shutil.rmtree(references)
references.mkdir()


def small(image):
    image = image.convert("L")
    height = max(1, round(image.height * WIDTH / image.width))
    return image.resize((WIDTH, height), Image.BOX)


manifest = []
for deck in decks:
    deck_id = deck.stem
    pdf = work / "pdf" / f"{deck_id}.pdf"
    sha = hashlib.sha256(deck.read_bytes()).hexdigest()
    document = pypdfium2.PdfDocument(str(pdf))
    pages = len(document)
    lines_by_page = []
    with pdfplumber.open(str(pdf)) as plumber:
        for index, page in enumerate(plumber.pages):
            lines = []
            for line in page.extract_text_lines(return_chars=True):
                chars = [c for c in line["chars"] if c["text"].strip() and abs(c["matrix"][1]) < 0.01 and abs(c["matrix"][2]) < 0.01]
                if not chars:
                    continue
                lines.append({
                    "x": round(min(c["x0"] for c in chars), 2),
                    "baseline": round(page.height - chars[0]["matrix"][5], 2),
                })
            lines_by_page.append({"width": round(float(page.width), 2), "height": round(float(page.height), 2), "lines": lines})
    for index in range(pages):
        poppler = work / f"{deck_id}-{index}"
        subprocess.run(["pdftoppm", "-r", str(DPI), "-f", str(index + 1), "-l", str(index + 1), "-png", "-singlefile", str(pdf), str(poppler)], check=True)
        small(Image.open(f"{poppler}.png")).save(references / f"{deck_id}-{index + 1}.poppler.png", optimize=True)
        bitmap = document[index].render(scale=DPI / 72).to_pil()
        small(bitmap).save(references / f"{deck_id}-{index + 1}.pdfium.png", optimize=True)
    relative = deck.relative_to(ROOT.parent) if deck.is_relative_to(ROOT.parent) else deck
    manifest.append({
        "id": deck_id,
        "file": str(relative),
        "sha256": sha,
        "slides": pages,
        "source": "make_corpus.py (python-pptx)" if deck.parent.name == "decks" else "fixture shared with core/tests/pptx_import",
        "licence": "project licence, generated or written for Iqleb",
        "pixels": deck_id not in UNSUPPORTED,
        "lines": lines_by_page,
    })

(ROOT / "manifest.json").write_text(json.dumps(manifest, indent=1, ensure_ascii=False) + "\n")
print(len(manifest), "decks", sum(entry["slides"] for entry in manifest), "slides")
