import argparse
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import zipfile

from PIL import Image

TITLE = "The Lantern Ledger"
AUTHOR = "Mira Invented"
SECOND = "Tomas Imagined"
LINK = "https://example.org/ledger?a=1&b=2"
RED = (200, 40, 60)
BOOK = """---
title: The Lantern Ledger
author:
- Mira Invented
lang: en
---

# First harvest

A ledger of **heavy** and *light* lanterns, with `code 7`, ~~struck~~ words, H~2~O and x^2^.

See [the register](https://example.org/ledger?a=1&b=2). Symbols: < > & "quoted" — café 12,5 €.

## Stock

- Brass: 41
    - Small: 17
- Tin: 9

3. Third
4. Fourth

| Item | Count | Price |
|------|------:|------:|
| Brass | 41 | 3.50 |
| Tin | 9 | -0.25 |

> Count twice.

```
  indented line
a\\tb
```

![a red dot](dot.png)

# حساب الفوانيس

لدينا 25 فانوسا في المخزن.

A note here.[^1]

[^1]: The footnote says 88.
"""
PHRASES = (
    "First harvest",
    "A ledger of heavy and light lanterns, with code 7, struck words, H2O and x2.",
    "See the register. Symbols: < > & “quoted” — café 12,5 €.",
    "Stock",
    "Brass: 41",
    "Small: 17",
    "Tin: 9",
    "Third",
    "Fourth",
    "Item",
    "Count",
    "Price",
    "Brass",
    "41",
    "3.50",
    "Tin",
    "9",
    "-0.25",
    "Count twice.",
    "indented line",
    "a\\tb",
    "حساب الفوانيس",
    "لدينا 25 فانوسا في المخزن.",
    "A note here.",
    "The footnote says 88.",
)
ORDINARY = ('"quoted"', "“quoted”")
RESULTS = []


def check(name, got, want):
    ok = got == want
    label = "ok" if ok else "DIFFERENT"
    RESULTS.append(label)
    print(f"{label}: {name}" + ("" if ok else f": got {got!r}, want {want!r}"))


def call(folder, *command):
    return subprocess.run(
        [str(part) for part in command],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=300,
    )


def run(folder, *command):
    done = call(folder, *command)
    if done.returncode:
        raise RuntimeError(f"{command}: exit {done.returncode}: {done.stderr}")
    return done.stdout


def missing(text, phrases):
    text = " ".join(text.replace(*ORDINARY).split())
    at, lost = 0, []
    for phrase in phrases:
        found = text.find(phrase, at)
        if found < 0:
            lost.append(phrase)
        else:
            at = found + len(phrase)
    return lost


def inline(nodes):
    out = []
    for node in nodes:
        kind, value = node["t"], node.get("c")
        if kind == "Str":
            out.append(value)
        elif kind in ("Space", "SoftBreak", "LineBreak"):
            out.append(" ")
        elif kind in ("Code", "Math"):
            out.append(value[1])
        elif kind in ("Span", "Link", "Image"):
            out.append(inline(value[1]))
        elif kind == "Quoted":
            out.append(f"“{inline(value[1])}”")
        elif kind in ("Emph", "Strong", "Strikeout", "Superscript", "Subscript", "Underline"):
            out.append(inline(value))
    return "".join(out)


def walk(node, found):
    if isinstance(node, list):
        for item in node:
            walk(item, found)
    elif isinstance(node, dict):
        kind, value = node.get("t"), node.get("c")
        if kind == "Header":
            found["headings"].append((value[0], inline(value[2])))
        elif kind in ("Strong", "Emph"):
            found[kind].add(inline(value))
        elif kind == "Link":
            found["links"].add(value[2][0])
        elif kind == "BulletList":
            found["bullets"].append([inline(item[0]["c"]) for item in value])
        elif kind == "OrderedList":
            found["ordered"].append((value[0][0], [inline(item[0]["c"]) for item in value[1]]))
        elif kind == "Table":
            found["cells"] += cells(value)
        walk(value, found)


def cells(table):
    head, bodies = table[3][1], table[4]
    rows = list(head)
    for body in bodies:
        rows += body[2] + body[3]
    return [[inline(block["c"]) for cell in row[1] for block in cell[4]] for row in rows]


def structure(folder, path):
    found = {"headings": [], "Strong": set(), "Emph": set(), "links": set()}
    found.update(bullets=[], ordered=[], cells=[])
    walk(json.loads(run(folder, "pandoc", path, "-t", "json"))["blocks"], found)
    return found


def compare_structure(folder, name, path):
    got = structure(folder, path)
    headings = [h for h in got["headings"] if h[1] in ("First harvest", "Stock", "حساب الفوانيس")]
    check(f"{name}: headings", headings, [(1, "First harvest"), (2, "Stock"), (1, "حساب الفوانيس")])
    check(f"{name}: bold and italic", ("heavy" in got["Strong"], "light" in got["Emph"]), (True, True))
    check(f"{name}: link", LINK in got["links"], True)
    check(f"{name}: nested list", ["Small: 17"] in got["bullets"], True)
    check(f"{name}: ordered start", (3, ["Third", "Fourth"]) in got["ordered"], True)
    check(
        f"{name}: table",
        got["cells"],
        [["Item", "Count", "Price"], ["Brass", "41", "3.50"], ["Tin", "9", "-0.25"]],
    )


def office_metadata(path):
    with zipfile.ZipFile(path) as package:
        core = package.read("docProps/core.xml").decode()
        media = [n for n in package.namelist() if n.startswith("word/media/")]
        pictures = [Image.open(io.BytesIO(package.read(n))).convert("RGB").getcolors() for n in media]
    creator = core.partition("<dc:creator>")[2].partition("<")[0]
    title = core.partition("<dc:title>")[2].partition("<")[0]
    return title, creator, pictures


def plain_words(folder, path):
    text = run(folder, "pandoc", path, "-t", "plain", "--wrap=none")
    return text.replace("_", "").replace("~~", "")


def read_checks(folder, iqleb, name, source, lost, structured):
    text = folder / f"{name}.txt"
    run(folder, iqleb, "convert", source, "--to", "plain-text", "-o", text)
    phrases = [p for p in PHRASES if p not in lost]
    check(f"{name}: plain text", missing(text.read_text(), phrases), [])
    markdown = folder / f"{name}.md"
    run(folder, iqleb, "convert", source, "--to", "markdown", "-o", markdown)
    check(f"{name}: markdown text", missing(plain_words(folder, markdown), phrases), [])
    if structured:
        compare_structure(folder, f"{name}: markdown", markdown)
    document = folder / f"{name}.docx"
    run(folder, iqleb, "convert", source, "--to", "docx", "-o", document)
    check(f"{name}: docx text", missing(plain_words(folder, document), phrases), [])
    title, creator, pictures = office_metadata(document)
    check(f"{name}: docx title and author", (title, creator), (TITLE, AUTHOR))
    check(f"{name}: docx picture pixels", pictures, [[(600, RED)]])
    if structured:
        compare_structure(folder, f"{name}: docx", document)


def written_checks(folder, iqleb, name, source, title, author, pictures, phrases):
    book = folder / f"{name}.epub"
    run(folder, iqleb, "convert", source, "--to", "epub", "-o", book)
    done = call(folder, sys.executable, "-I", "-m", "epubcheck", book)
    check(f"{name}: EPUBCheck exit", done.returncode, 0)
    media = folder / f"{name}-media"
    read = json.loads(run(folder, "pandoc", book, "-t", "json", f"--extract-media={media}"))["meta"]
    check(f"{name}: pandoc title", inline(read["title"]["c"]), title)
    check(f"{name}: pandoc author", inline(read["author"]["c"]) if "author" in read else None, author)
    images = [Image.open(p).convert("RGB").getcolors() for p in sorted(media.rglob("*.png"))]
    check(f"{name}: pandoc picture pixels", images, pictures)
    check(f"{name}: pandoc words", missing(plain_words(folder, book), phrases), [])
    calibre = folder / f"{name}-calibre.txt"
    run(folder, "ebook-convert", book, calibre)
    check(f"{name}: calibre words", missing(calibre.read_text(), phrases), [])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("iqleb", type=pathlib.Path)
    iqleb = parser.parse_args().iqleb.resolve()
    with tempfile.TemporaryDirectory() as temporary:
        folder = pathlib.Path(temporary)
        Image.new("RGB", (30, 20), RED).save(folder / "dot.png")
        (folder / "book.md").write_text(BOOK)
        for made, flags in (
            ("pandoc3.epub", ()),
            ("pandoc2.epub", ("-t", "epub2")),
            ("pandoc.fb2", ("-s",)),
            ("book.html", ("-s",)),
            ("book.docx", ()),
        ):
            run(folder, "pandoc", "book.md", *flags, "-o", made)
        run(folder, "ebook-convert", "book.html", "calibre2.epub", "--epub-version", "2")
        run(folder, "ebook-convert", "book.html", "calibre.fb2")
        run(folder, "soffice", "--headless", "--convert-to", "epub", "book.docx")
        (folder / "book.epub").rename(folder / "office.epub")
        run(folder, "zip", "-q", "zipped.fb2.zip", "pandoc.fb2")
        office_lost = ("Item", "Count", "Price")
        for name, source, lost, structured in (
            ("pandoc-epub3", "pandoc3.epub", (), True),
            ("pandoc-epub2", "pandoc2.epub", (), True),
            ("calibre-epub2", "calibre2.epub", (), True),
            ("office-epub", "office.epub", office_lost, False),
            ("pandoc-fb2", "pandoc.fb2", (), False),
            ("calibre-fb2", "calibre.fb2", (), False),
            ("pandoc-fb2-zip", "zipped.fb2.zip", (), False),
        ):
            read_checks(folder, iqleb, name, folder / source, lost, structured)

        for kind, flags in (("epub", ()), ("fb2", ("-s",))):
            (folder / "two.md").write_text(BOOK.replace(f"- {AUTHOR}\n", f"- {AUTHOR}\n- {SECOND}\n"))
            run(folder, "pandoc", "two.md", *flags, "-o", f"two.{kind}")
            done = call(folder, iqleb, "convert", f"two.{kind}", "-o", f"two-{kind}.docx")
            got = office_metadata(folder / f"two-{kind}.docx")[1] if done.returncode == 0 else done.stderr
            check(f"two authors: {kind} to docx", got, f"{AUTHOR}; {SECOND}")

        literal = [p.replace("H2O and x2.", "H~2~O and x^2^.") for p in PHRASES]
        written_checks(
            folder, iqleb, "from-markdown", folder / "book.md", "First harvest", None, [], literal
        )
        written_checks(
            folder, iqleb, "from-docx", folder / "book.docx", TITLE, AUTHOR, [[(600, RED)]], PHRASES
        )
        (folder / "plain.txt").write_text("Lantern 41\n\nلدينا 25 فانوسا\n")
        written_checks(
            folder, iqleb, "from-text", folder / "plain.txt", "plain", None, [], ("Lantern 41", "لدينا 25 فانوسا")
        )
        (folder / "simple.md").write_text("# Lantern 41\n\nBrass and tin, counted twice.\n")
        run(folder, "pandoc", "simple.md", "-o", "simple.docx")
        run(folder, "soffice", "--headless", "--convert-to", "pdf", "simple.docx")
        written_checks(
            folder, iqleb, "from-pdf", folder / "simple.pdf", "Lantern 41", None, [],
            ("Lantern 41", "Brass and tin, counted twice."),
        )

        for suffix in ("mobi", "azw3"):
            run(folder, "ebook-convert", "book.html", f"kindle.{suffix}")
            done = call(folder, iqleb, "convert", f"kindle.{suffix}", "-o", "kindle.docx")
            check(f"{suffix}: refused", (done.returncode, "doesn't convert Kindle" in done.stderr), (1, True))

        pages = (("1", (255, 0, 0)), ("2", (0, 255, 0)), ("10", (0, 0, 255)))
        for number, colour in pages:
            Image.new("RGB", (20 + int(number), 30), colour).save(folder / f"{number}.png")
        run(folder, "zip", "-q", "comic.cbz", "10.png", "1.png", "2.png")
        run(folder, "7z", "a", "comic.cb7", "10.png", "1.png", "2.png")
        for comic in ("comic.cbz", "comic.cb7"):
            run(folder, iqleb, "convert", comic, "--to", "pdf", "-o", f"{comic}.pdf")
            run(folder, "pdfimages", "-png", f"{comic}.pdf", f"{comic}-page")
            got = [
                Image.open(path).convert("RGB").getcolors()
                for path in sorted(folder.glob(f"{comic}-page-*.png"))
            ]
            check(f"{comic}: pages in number order", got, [[((20 + int(n)) * 30, c)] for n, c in pages])

    bad = RESULTS.count("DIFFERENT")
    print(f"{len(RESULTS)} checks, {bad} differences")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
