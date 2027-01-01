import json
import os
import subprocess
import sys
import tempfile

import pypdfium2
from PIL import Image, ImageChops
from pypdf import PdfReader

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIXTURES = os.path.join(ROOT, "scripts", "fixtures", "svg")
IQLEB = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "debug", "iqleb")
TOLERANCE = 24
MAX_RATIO = 0.03
PDF_MAX_RATIO = 0.002
POPPLER_MAX_MEAN_ERROR = 20.0
ZOOM = 8


def run(*args):
    done = subprocess.run(args, capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"{' '.join(args)}\n{done.stdout}\n{done.stderr}")
    return done


def over_white(image):
    background = Image.new("RGBA", image.size, (255, 255, 255, 255))
    return Image.alpha_composite(background, image.convert("RGBA")).convert("RGB")


def mean_error(a, b):
    diff = ImageChops.difference(over_white(a), over_white(b)).convert("L")
    histogram = diff.histogram()
    return sum(level * count for level, count in enumerate(histogram)) / (a.size[0] * a.size[1])


def extracted_picture(pdf, work, stem):
    prefix = os.path.join(work, stem + "-image")
    run("pdfimages", "-png", pdf, prefix)
    colour = Image.open(prefix + "-000.png").convert("RGB")
    alpha_path = prefix + "-001.png"
    alpha = Image.open(alpha_path).convert("L") if os.path.exists(alpha_path) else Image.new("L", colour.size, 255)
    picture = colour.convert("RGBA")
    picture.putalpha(alpha)
    return picture


def differing(a, b):
    if a.size != b.size:
        return 1.0, 255
    diff = ImageChops.difference(over_white(a), over_white(b)).convert("L")
    histogram = diff.histogram()
    over = sum(histogram[TOLERANCE + 1:])
    worst = max(i for i, count in enumerate(histogram) if count)
    return over / (a.size[0] * a.size[1]), worst


def vector_content(pdf):
    page = PdfReader(pdf).pages[0]
    form = page["/Resources"]["/XObject"]["/Pic"].get_object()
    return page.get_contents().get_data().decode("latin1"), form.get_data().decode("latin1")


def cairo_render(pdf, work, stem, dpi):
    prefix = os.path.join(work, f"{stem}-cairo{dpi}")
    run("pdftocairo", "-r", str(dpi), "-png", "-singlefile", pdf, prefix)
    return Image.open(prefix + ".png").convert("RGBA")


SCALE = 2


def check_scaled(names, work, reference, failures):
    rows = []
    for name in names:
        stem = name[:-4]
        source = os.path.join(FIXTURES, name)
        base = Image.open(os.path.join(work, stem + ".png"))
        png = os.path.join(work, stem + "-scaled.png")
        run(IQLEB, "convert", "--to", "png", "--svg-size", f"{SCALE}x", "-o", png, source)
        ours = Image.open(png).convert("RGBA")
        expected_size = (base.size[0] * SCALE, base.size[1] * SCALE)
        if ours.size != expected_size:
            failures.append(f"{name}: --svg-size {SCALE}x is {ours.size}, not {expected_size}")
        dpi = Image.open(png).info.get("dpi", (0, 0))
        if abs(dpi[0] - 96 * SCALE) > 0.5 or abs(dpi[1] - 96 * SCALE) > 0.5:
            failures.append(f"{name}: --svg-size {SCALE}x records {dpi} dpi, not {96 * SCALE}")
        ratio, _ = differing(ours, Image.open(os.path.join(reference, f"{stem}@{SCALE}x.png")).convert("RGBA"))
        if ratio > MAX_RATIO:
            failures.append(f"{name}: {SCALE}x differs from Chromium at {SCALE}x in {ratio:.4f} of pixels")
        expected = [base.size[0] * 0.75, base.size[1] * 0.75]
        image_pdf = os.path.join(work, stem + "-scaled-image.pdf")
        run(IQLEB, "convert", "--to", "pdf", "--svg-pdf", "image", "--svg-size", f"{SCALE}x", "-o", image_pdf, source)
        vector_pdf = os.path.join(work, stem + "-scaled-vector.pdf")
        run(IQLEB, "convert", "--to", "pdf", "--svg-size", f"{SCALE}x", "-o", vector_pdf, source)
        for label, pdf in (("image", image_pdf), ("vector", vector_pdf)):
            box = [float(v) for v in PdfReader(pdf).pages[0].mediabox]
            if abs(box[2] - expected[0]) > 0.01 or abs(box[3] - expected[1]) > 0.01:
                failures.append(f"{name}: the {SCALE}x {label} PDF page {box} is not the SVG's own size {expected}")
        extracted = extracted_picture(image_pdf, work, stem + "-scaled-image")
        if extracted.size != ours.size:
            failures.append(f"{name}: the {SCALE}x image PDF holds a {extracted.size} picture, not {ours.size}")
        pdfium = pypdfium2.PdfDocument(image_pdf)[0].render(scale=96 * SCALE / 72).to_pil().convert("RGBA")
        pdfium_ratio, _ = differing(ours, pdfium)
        if pdfium_ratio > PDF_MAX_RATIO:
            failures.append(f"{name}: pdfium differs from the {SCALE}x PNG in {pdfium_ratio:.4f} of pixels")
        rows.append({"fixture": name, "scaled_size": list(ours.size), "dpi": list(dpi), "chromium_ratio": round(ratio, 5), "pdfium_ratio": round(pdfium_ratio, 5)})
    return rows


def main():
    names = sorted(f for f in os.listdir(FIXTURES) if f.endswith(".svg"))
    failures = []
    with tempfile.TemporaryDirectory() as work:
        jobs = []
        for name in names:
            png = os.path.join(work, name[:-4] + ".png")
            run(IQLEB, "convert", "--to", "png", "-o", png, os.path.join(FIXTURES, name))
            width, height = Image.open(png).size
            jobs.append(f"{os.path.join(FIXTURES, name)}:{width}:{height}")
        reference = os.path.join(work, "reference")
        os.makedirs(reference)
        run("node", os.path.join(ROOT, "scripts", "chromium-svg-reference.mjs"), reference, *jobs)
        run("node", os.path.join(ROOT, "scripts", "chromium-svg-reference.mjs"), reference, *[f"{job}:{SCALE}" for job in jobs])
        zoomed = os.path.join(work, "zoomed")
        os.makedirs(zoomed)
        run(
            "node",
            os.path.join(ROOT, "scripts", "chromium-svg-reference.mjs"),
            zoomed,
            *[":".join([job.split(":")[0], str(int(job.split(":")[1]) * ZOOM), str(int(job.split(":")[2]) * ZOOM)]) for job in jobs],
        )
        rows = []
        for name in names:
            stem = name[:-4]
            ours = Image.open(os.path.join(work, stem + ".png")).convert("RGBA")
            ratio, worst = differing(ours, Image.open(os.path.join(reference, stem + ".png")).convert("RGBA"))
            row = {"fixture": name, "size": list(ours.size), "chromium_ratio": round(ratio, 5), "chromium_worst": worst}
            if ratio > MAX_RATIO:
                failures.append(f"{name}: {ratio:.4f} of pixels differ from Chromium by more than {TOLERANCE}")
            pdf = os.path.join(work, stem + "-image.pdf")
            run(IQLEB, "convert", "--to", "pdf", "--svg-pdf", "image", "-o", pdf, os.path.join(FIXTURES, name))
            reader = PdfReader(pdf)
            page = reader.pages[0]
            box = [float(v) for v in page.mediabox]
            expected = [ours.size[0] * 0.75, ours.size[1] * 0.75]
            if len(reader.pages) != 1 or abs(box[2] - expected[0]) > 0.01 or abs(box[3] - expected[1]) > 0.01:
                failures.append(f"{name}: page geometry {box} is not {expected}")
            content = page.get_contents().get_data().decode("latin1")
            if "/Im0 Do" not in content or any(op in content for op in (" re", " m ", " l ", " c ")):
                failures.append(f"{name}: the page is not a single embedded picture: {content!r}")
            row["pdf_page_pt"] = box[2:]
            extracted = extracted_picture(pdf, work, stem)
            row["pdfimages_exact"] = list(extracted.getdata()) == [
                px if px[3] else (0, 0, 0, 0) for px in ours.getdata()
            ] or list(extracted.getdata()) == list(ours.getdata())
            if not row["pdfimages_exact"]:
                failures.append(f"{name}: the picture poppler extracts from the PDF is not the PNG's pixels")
            poppler = os.path.join(work, stem + "-poppler")
            run("pdftoppm", "-r", "96", "-png", "-singlefile", pdf, poppler)
            pdfium_page = pypdfium2.PdfDocument(pdf)[0]
            pdfium = pdfium_page.render(scale=96 / 72).to_pil().convert("RGBA")
            ratio, worst = differing(ours, pdfium)
            row["pdfium_ratio"] = round(ratio, 5)
            row["pdfium_worst"] = worst
            if ratio > PDF_MAX_RATIO:
                failures.append(f"{name}: pdfium differs from the PNG in {ratio:.4f} of pixels")
            error = mean_error(ours, Image.open(poppler + ".png").convert("RGBA"))
            row["poppler_mean_error"] = round(error, 3)
            if error > POPPLER_MAX_MEAN_ERROR:
                failures.append(f"{name}: poppler's page render is {error:.2f} off the PNG on average")
            vector = os.path.join(work, stem + "-vector.pdf")
            done = run(IQLEB, "convert", "--to", "pdf", "--json", "-o", vector, os.path.join(FIXTURES, name))
            result = json.loads(done.stdout)["results"][0]
            fidelity = result["document"]["fidelity"]
            pictures = [note for note in result.get("notes", []) if "drawn as" in note]
            row["vector_fidelity"] = fidelity
            row["vector_pictures_in_place"] = len(pictures)
            reader = PdfReader(vector)
            vbox = [float(v) for v in reader.pages[0].mediabox]
            if len(reader.pages) != 1 or abs(vbox[2] - expected[0]) > 0.01 or abs(vbox[3] - expected[1]) > 0.01:
                failures.append(f"{name}: vector page geometry {vbox} is not {expected}")
            page_content, drawing = vector_content(vector)
            if "/Pic Do" not in page_content or (" m\n" in drawing) != (fidelity == "vector-pages"):
                failures.append(f"{name}: fidelity {fidelity} does not match the page drawing: {page_content!r}")
            vector_pdfium = pypdfium2.PdfDocument(vector)[0].render(scale=96 / 72).to_pil().convert("RGBA")
            reference_png = Image.open(os.path.join(reference, stem + ".png")).convert("RGBA")
            ratio, worst = differing(reference_png, vector_pdfium)
            row["vector_pdfium_vs_chromium"] = round(ratio, 5)
            if ratio > MAX_RATIO:
                failures.append(f"{name}: the vector page in pdfium differs from Chromium in {ratio:.4f} of pixels by more than {TOLERANCE}")
            ratio, worst = differing(reference_png, cairo_render(vector, work, stem, 96))
            row["vector_poppler_cairo_vs_chromium"] = round(ratio, 5)
            if ratio > MAX_RATIO:
                failures.append(f"{name}: the vector page in poppler differs from Chromium in {ratio:.4f} of pixels by more than {TOLERANCE}")
            if not pictures:
                big = Image.open(os.path.join(zoomed, stem + ".png")).convert("RGBA")
                pdfium_zoom = pypdfium2.PdfDocument(vector)[0].render(scale=96 / 72 * ZOOM).to_pil().convert("RGBA")
                ratio, worst = differing(big, pdfium_zoom)
                row["vector_pdfium_800_vs_chromium"] = round(ratio, 5)
                if ratio > MAX_RATIO:
                    failures.append(f"{name}: at {ZOOM * 100}% the vector page in pdfium differs from Chromium in {ratio:.4f} of pixels")
                ratio, worst = differing(big, cairo_render(vector, work, stem, 96 * ZOOM))
                row["vector_poppler_cairo_800_vs_chromium"] = round(ratio, 5)
                if ratio > MAX_RATIO:
                    failures.append(f"{name}: at {ZOOM * 100}% the vector page in poppler differs from Chromium in {ratio:.4f} of pixels")
            splash = os.path.join(work, stem + "-vector-splash")
            run("pdftoppm", "-r", "96", "-png", "-singlefile", vector, splash)
            row["vector_poppler_splash_mean_error"] = round(mean_error(reference_png, Image.open(splash + ".png").convert("RGBA")), 3)
            rows.append(row)
        scaled_rows = check_scaled(names, work, reference, failures)
    print(json.dumps(rows, indent=1))
    print(json.dumps(scaled_rows, indent=1))
    if failures:
        sys.exit("\n".join(failures))
    print(
        f"ok: {len(names)} fixtures, each also at --svg-size {SCALE}x (192 dpi, Chromium at device scale {SCALE}, the PDF page unchanged); PNG within {MAX_RATIO} of Chromium at tolerance {TOLERANCE}; "
        f"the image PDF's picture is the PNG's pixels (pdfimages), pdfium within {PDF_MAX_RATIO} and poppler within a mean error of {POPPLER_MAX_MEAN_ERROR}; "
        f"the vector PDF is within {MAX_RATIO} of Chromium in pdfium and poppler (cairo) at 100%, and, where nothing is a picture in place, at {ZOOM * 100}%"
    )


main()
