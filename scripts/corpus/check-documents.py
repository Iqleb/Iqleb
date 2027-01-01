import argparse
import json
import pathlib
import subprocess
import sys
import tempfile

SOURCE = """# Heading one

A paragraph with **bold**, *italic*, 007 and a [link](https://example.com/a?b=1&c=2).

## العنوان الثاني

فقرة عربية مع رقم ١٢٣ و 45% من النص. Mixed with English.

- first item
- second item
    - nested item

| Name | Qty |
|------|-----|
| a    | 007 |
| b    | -5  |

Last line: < > & " quotes.
"""
TEXT = [
    "h1 Heading one",
    "p A paragraph with <b>bold</b>, <i>italic</i>, 007 and a <a https://example.com/a?b=1&c=2>link</a>.",
    "h2 العنوان الثاني",
    "p فقرة عربية مع رقم ١٢٣ و 45% من النص. Mixed with English.",
]
LIST = ["list", "li", "  p first item", "li", "  p second item", "  list", "  li", "    p nested item"]
TABLE = ["table", "head Name | Qty", "row a | 007", "row b | -5"]
BOLD_HEADER = ["table", "head <b>Name</b> | <b>Qty</b>", *TABLE[2:]]
END = ['p Last line: < > & " quotes.']
WANT = [*TEXT, *LIST, *TABLE, *END]
READ = {
    "docx": ("docx", WANT),
    "odt": ("odt", [*TEXT, *LIST, *BOLD_HEADER, *END]),
    "rtf": ("rtf", [*TEXT, "p • first item", "p • second item", "p – nested item", *TABLE, *END]),
    "epub": ("epub3", WANT),
    "html": ("html5", [*TEXT, *LIST, *BOLD_HEADER, *END]),
    "fb2": ("fb2", [*TEXT, "p •\u00a0first item", "p •\u00a0second item", "p •\u00a0•\u00a0nested item", *BOLD_HEADER, *END]),
    "rst": ("rst", WANT),
    "adoc": ("asciidoc", ["h2 Heading one", TEXT[1], "h3 العنوان الثاني", *WANT[3:]]),
    "ipynb": ("ipynb", WANT),
}
LIST_SOURCE = "- first item\n- second item\n    - nested item\n\n"
TABLE_SOURCE = SOURCE[SOURCE.index("| Name"):SOURCE.index("Last line")]
PDF_TEXT = [TEXT[0], "p A paragraph with bold, italic, 007 and a <a https://example.com/a?b=1&c=2>link.</a>", *TEXT[2:]]
PDF = {
    "list": (SOURCE.replace(TABLE_SOURCE, ""), [*PDF_TEXT, *LIST[:5], "li", "  p nested item", *END]),
    "table": (SOURCE.replace(LIST_SOURCE, ""), [*PDF_TEXT, *TABLE, *END]),
}
WRITTEN = {
    "docx": WANT,
    "odt": [*TEXT, *LIST, "table", "head  | ", "row Name | Qty", *TABLE[2:], *END],
    "html": WANT,
    "epub": WANT,
}


def inline(items):
    text = ""
    for item in items:
        kind, content = item["t"], item.get("c")
        if kind == "Str":
            text += content
        elif kind in ("Space", "SoftBreak"):
            text += " "
        elif kind == "Strong":
            text += f"<b>{inline(content)}</b>"
        elif kind == "Emph":
            text += f"<i>{inline(content)}</i>"
        elif kind == "Link":
            text += f"<a {content[2][0]}>{inline(content[1])}</a>"
        elif kind == "Span":
            text += inline(content[1])
        else:
            text += f"<?{kind}>"
    return text


def anchor_only(block):
    content = block.get("c")
    return block["t"] == "Para" and len(content) == 1 and content[0]["t"] == "Span" and not content[0]["c"][1]


def outline(blocks, depth=0):
    for block in blocks:
        kind, content = block["t"], block.get("c")
        if anchor_only(block):
            continue
        if kind == "Header":
            yield f"h{content[0]} {inline(content[2])}"
        elif kind in ("Para", "Plain"):
            yield f"{'  ' * depth}p {inline(content)}"
        elif kind == "BulletList":
            yield f"{'  ' * depth}list"
            for item in content:
                yield f"{'  ' * depth}li"
                yield from outline(item, depth + 1)
        elif kind == "Div":
            yield from outline(content[1], depth)
        elif kind == "Table":
            yield f"{'  ' * depth}table"
            yield from outline(content[1][1], depth)
            head = [("head", row) for row in content[3][1]]
            rest = [("row", row) for body in content[4] for row in body[2] + body[3]] + [("foot", row) for row in content[5][1]]
            for part, row in head + rest:
                cells = ["/".join(line.removeprefix("p ") for line in outline(cell[4])) + "".join(f" span={span}" for span in cell[2:4] if span != 1) for cell in row[1]]
                yield f"{part} " + " | ".join(cells)
        else:
            yield f"?{kind}"


def pandoc(*args, text=""):
    return subprocess.run(["pandoc", *args], capture_output=True, check=True, input=text.encode(), timeout=120).stdout


def office(source, target, work):
    source.with_suffix(f".{target}").unlink(missing_ok=True)
    subprocess.run(["soffice", f"-env:UserInstallation={(work / 'profile').as_uri()}", "--headless", "--convert-to", target, "--outdir", str(work), str(source)], capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=180)


def read(path, reader):
    return list(outline(json.loads(pandoc("-f", reader, "-t", "json", str(path)))["blocks"]))


class Run:
    def __init__(self, binary, work):
        self.binary = binary
        self.work = work
        self.problems = []
        self.checks = 0

    def convert(self, source, target):
        out = self.work / f"{source.name}.out.{target}"
        out.unlink(missing_ok=True)
        run = subprocess.run([self.binary, "convert", str(source), "--to", target, "-o", str(out), "--overwrite"], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
        if run.returncode != 0:
            raise SystemExit(f"{source.name} to {target}: {run.stdout}{run.stderr}")
        return out

    def compare(self, label, got, want):
        self.checks += 1
        print(f"{'PASS' if got == want else 'DIFF':5} {label}")
        if got != want:
            self.problems.append(f"{label}: missing {[line for line in want if line not in got]}, unexpected {[line for line in got if line not in want]}, got {got}")


def main():
    parser = argparse.ArgumentParser(description="Check document conversions against pandoc and LibreOffice.")
    parser.add_argument("binary")
    parser.add_argument("--keep")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        work = pathlib.Path(args.keep or temporary).resolve()
        work.mkdir(parents=True, exist_ok=True)
        run = Run(str(pathlib.Path(args.binary).resolve()), work)
        print(pandoc("--version").decode().splitlines()[0])
        print(subprocess.run(["soffice", "--version"], capture_output=True, text=True, check=True, stdin=subprocess.DEVNULL, timeout=60).stdout.strip())
        source = work / "source.md"
        source.write_text(SOURCE, encoding="utf-8")
        for extension, (writer, want) in READ.items():
            made = work / f"pandoc.{extension}"
            pandoc("-f", "markdown-smart", "-t", writer, "-s", "-o", str(made), str(source))
            run.compare(f"read {extension} written by pandoc", read(run.convert(made, "markdown"), "gfm"), want)
        for name, (text, want) in PDF.items():
            page = work / f"{name}.docx"
            pandoc("-f", "markdown-smart", "-t", "docx", "-s", "-o", str(page), "-", text=text)
            office(page, "pdf", work)
            run.compare(f"read pdf with a {name} written by LibreOffice", read(run.convert(page.with_suffix(".pdf"), "markdown"), "gfm"), want)
        for target, want in WRITTEN.items():
            run.compare(f"markdown to {target}", read(run.convert(source, target), target), want)
    print(f"{run.checks} checks, {len(run.problems)} problems")
    for problem in run.problems:
        print(problem, file=sys.stderr)
    return 1 if run.problems else 0


if __name__ == "__main__":
    sys.exit(main())
