"""Generate Contents fixtures and compare CLI output with pypdf extraction."""

import argparse
import io
import json
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
import zlib
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[2] / "core/tests/fixtures/pdf"
CASES = {
    "ordered": [
        b"BT /F1 12 Tf 72 720 Td (First) Tj ET",
        b"BT /F1 12 Tf 72 700 Td (Second) Tj ET",
    ],
    "text-state": [
        b"BT /F1 18 Tf 1 0 0 1 72 720 Tm (First) Tj",
        b"1 0 0 1 72 690 Tm (Second)",
        b"Tj ET",
    ],
    "graphics-state": [
        b"q 80 0 0 80 72 500 cm",
        b"/Im1 Do q .5 0 0 .5 1.5 .5 cm /Im1 Do",
        b"Q /Im1 Do Q",
    ],
    "repeated": [b"BT /F1 12 Tf 72 720 Td (Again) Tj ET"] * 2,
}


def stream(data, dictionary=b"", compressed=False):
    if compressed:
        data = zlib.compress(data)
        dictionary += b" /Filter /FlateDecode"
    return (b"<< /Length " + str(len(data)).encode() + dictionary
            + b" >>\nstream\n" + data + b"\nendstream")


def pdf_bytes(parts, array, repeated=False):
    from PIL import Image

    jpeg = io.BytesIO()
    Image.new("RGB", (1, 1), (210, 40, 40)).save(jpeg, format="JPEG")
    ids = [6, 4, 7][:len(parts)] if array else [4]
    if array and repeated:
        ids = [4, 4]
    contents = (b"[" + b" ".join(f"{i} 0 R".encode() for i in ids) + b"]"
                if array else b"4 0 R")
    objects = {
        1: b"<< /Type /Catalog /Pages 2 0 R >>",
        2: b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        3: (b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
            b"/Resources << /Font << /F1 5 0 R >> /XObject << /Im1 8 0 R >> >> "
            b"/Contents " + contents + b" >>"),
        5: b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        8: stream(jpeg.getvalue(), b" /Type /XObject /Subtype /Image /Width 1 /Height 1"
                  b" /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
    }
    for index, (object_id, part) in enumerate(zip(ids, parts if array else [b"\n".join(parts)])):
        objects[object_id] = stream(part, compressed=array and index == 1)
    data = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = {}
    for number, body in sorted(objects.items()):
        offsets[number] = len(data)
        data += f"{number} 0 obj\n".encode() + body + b"\nendobj\n"
    xref = len(data)
    data += b"xref\n0 9\n0000000000 65535 f \n"
    for number in range(1, 9):
        data += (f"{offsets[number]:010d} 00000 n \n".encode() if number in offsets
                 else b"0000000000 00000 f \n")
    data += f"trailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return bytes(data)


def validate(executable):
    import pypdf

    with tempfile.TemporaryDirectory(prefix="iqleb-pdf-contents-") as directory:
        for name in CASES:
            pages = [pypdf.PdfReader(FIXTURES / f"contents-{name}-{kind}.pdf", strict=True).pages[0]
                     for kind in ("scalar", "array")]
            assert pages[0].get_contents().operations == pages[1].get_contents().operations, name
            expected = pages[0].extract_text()
            assert pages[1].extract_text() == expected, name
            expected_words = ["Again", "Again"] if name == "repeated" else ["First", "Second"]
            if name == "graphics-state":
                assert sum(op == b"Do" for _, op in pages[1].get_contents().operations) == 3
                expected_words = []
            assert "".join(expected.split()) == "".join(expected_words), (name, expected)
            outputs = []
            for kind in ("scalar", "array"):
                source = FIXTURES / f"contents-{name}-{kind}.pdf"
                output = Path(directory) / f"{name}-{kind}.docx"
                result = subprocess.run([str(executable), "convert", str(source), "--to", "docx",
                                         "-o", str(output), "--json"], capture_output=True, check=True)
                report = json.loads(result.stdout)["results"][0]
                assert report["document"]["pages"] == 1 and report["document"]["fallbackPages"] == 0
                with zipfile.ZipFile(output) as package:
                    xml = ET.fromstring(package.read("word/document.xml"))
                    namespace = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
                    text = " ".join(node.text or "" for node in xml.iter(namespace + "t"))
                    if name == "graphics-state":
                        assert len(list(xml.iter(namespace + "drawing"))) == 3
                assert text.split() == expected_words, (name, kind, text)
                outputs.append(output.read_bytes())
            assert outputs[0] == outputs[1], name
            print(f"PASS {name}: pypdf {pypdf.__version__} scalar/array operations and text {expected!r} agree"
                  "; CLI DOCX text, drawings and bytes agree")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate", action="store_true")
    parser.add_argument("--iqleb", type=Path)
    args = parser.parse_args()
    if args.generate:
        for name, parts in CASES.items():
            for kind in ("scalar", "array"):
                (FIXTURES / f"contents-{name}-{kind}.pdf").write_bytes(
                    pdf_bytes(parts, kind == "array", name == "repeated"))
    if args.iqleb:
        validate(args.iqleb.resolve())
    if not args.generate and not args.iqleb:
        parser.error("select --generate or --iqleb")


if __name__ == "__main__":
    main()
