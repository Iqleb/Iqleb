import html
import re
import subprocess
import zipfile

from harness import Case

from .common import PANDOC, call, command, common_versions, filee, generate, iqleb, libreoffice, pandoc, rustyfiles

SECTIONS = 300
WORDS = "offline conversion keeps every file on your own computer without uploading anything".split()


def markdown(target):
    parts = ["# Benchmark report\n"]
    for index in range(1, SECTIONS + 1):
        sentence = " ".join(WORDS[(index + step) % len(WORDS)] for step in range(60))
        parts.append(f"## Section {index}\n\nMARK{index:05} {sentence}. Some **bold** and *italic* text with a [link](https://example.com/{index}).\n")
        parts.append("".join(f"- item {item} of section {index}\n" for item in range(1, 6)))
        parts.append(f"\n| key | value |\n|---|---|\n| alpha | {index} |\n| beta | {index * 7} |\n")
        parts.append("\n```\nprint('example')\n```\n")
    target.write_text("\n".join(parts))


def prose(target):
    parts = ["# Benchmark report\n"]
    for index in range(1, SECTIONS + 1):
        sentence = " ".join(WORDS[(index + step) % len(WORDS)] for step in range(120))
        parts.append(f"## Section {index}\n\nMARK{index:05} {sentence}.\n")
    target.write_text("\n".join(parts))


def by_pandoc(source, *extra):
    def build(target):
        call(PANDOC, source, "-o", target, *extra)

    return build


def make_pdf(source, profile):
    def build(target):
        work = target.parent / "pdf-build"
        work.mkdir(exist_ok=True)
        call("/opt/bench/lo/opt/libreoffice26.8/program/soffice", f"-env:UserInstallation=file://{profile}",
             "--headless", "--convert-to", "pdf", "--outdir", work, source)
        (work / f"{source.stem}.pdf").replace(target)

    return build


def text_of(path):
    suffix = path.suffix.lower()
    if suffix in (".docx", ".epub", ".odt"):
        with zipfile.ZipFile(path) as archive:
            chunks = [archive.read(name).decode("utf-8", "replace") for name in archive.namelist()
                      if name.endswith((".xml", ".html", ".xhtml"))]
        return re.sub(r"<[^>]+>", " ", " ".join(chunks))
    content = path.read_text(encoding="utf-8", errors="replace")
    if suffix == ".html":
        return html.unescape(re.sub(r"<[^>]+>", " ", content))
    return content.replace("\\", "")


def check(path):
    text = re.sub(r"\s+", " ", text_of(path))
    found = len(set(re.findall(r"MARK\d{5}", text)))
    if found != SECTIONS:
        raise ValueError(f"{found} of {SECTIONS} section markers present")
    return f"all {SECTIONS} section markers present"


def pdftotext():
    return command("txt", lambda s, o: ["/usr/bin/pdftotext", "-layout", s, o])


def cases(corpus, paths):
    md = generate(corpus / "report.md", markdown)
    docx = generate(corpus / "report.docx", by_pandoc(md))
    epub = generate(corpus / "report.epub", by_pandoc(md, "--metadata", "title=Benchmark report"))
    odt = generate(corpus / "report.odt", by_pandoc(md))
    page = generate(corpus / "report.html", by_pandoc(md, "-s", "--metadata", "title=Benchmark report"))
    pdf = generate(corpus / "report.pdf", make_pdf(docx, corpus / "lo-profile"))
    plain = generate(corpus / "prose.docx", by_pandoc(generate(corpus / "prose.md", prose)))
    prose_pdf = generate(corpus / "prose.pdf", make_pdf(plain, corpus / "lo-profile"))
    size = f"{SECTIONS} sections"
    text = "txt"

    return [
        Case("md_to_docx", "documents", f"Markdown to Word ({size})", [md], {
            "iqleb": iqleb(paths, "docx"), "pandoc": pandoc("docx"),
            "filee": filee(paths, "docx"), "rustyfiles": rustyfiles(paths, "docx"),
        }, check),
        Case("md_to_html", "documents", f"Markdown to HTML ({size})", [md], {
            "iqleb": iqleb(paths, "html"), "pandoc": pandoc("html", "-s"),
            "filee": filee(paths, "html"), "rustyfiles": rustyfiles(paths, "html"),
        }, check),
        Case("docx_to_md", "documents", f"Word to Markdown ({size})", [docx], {
            "iqleb": iqleb(paths, "md"), "pandoc": pandoc("md", "-t", "gfm"),
            "filee": filee(paths, "md"), "rustyfiles": rustyfiles(paths, "md"),
        }, check),
        Case("docx_to_txt", "documents", f"Word to plain text ({size})", [docx], {
            "iqleb": iqleb(paths, text), "pandoc": pandoc(text, "-t", "plain"),
            "libreoffice": libreoffice("txt:Text", "txt"),
            "filee": filee(paths, "txt"), "rustyfiles": rustyfiles(paths, "txt"),
        }, check),
        Case("html_to_md", "documents", f"HTML to Markdown ({size})", [page], {
            "iqleb": iqleb(paths, "md"), "pandoc": pandoc("md", "-t", "gfm"),
            "filee": filee(paths, "md"),
        }, check),
        Case("epub_to_md", "documents", f"EPUB to Markdown ({size})", [epub], {
            "iqleb": iqleb(paths, "md"), "pandoc": pandoc("md", "-t", "gfm"),
            "filee": filee(paths, "md"), "rustyfiles": rustyfiles(paths, "md"),
        }, check),
        Case("odt_to_md", "documents", f"OpenDocument text to Markdown ({size})", [odt], {
            "iqleb": iqleb(paths, "md"), "pandoc": pandoc("md", "-t", "gfm"),
            "filee": filee(paths, "md"), "rustyfiles": rustyfiles(paths, "md"),
        }, check),
        Case("pdf_to_txt", "documents", f"PDF with tables and lists to plain text ({size})", [pdf], {
            "iqleb": iqleb(paths, text), "pdftotext": pdftotext(),
            "filee": filee(paths, "txt"),
        }, check, "Iqleb refuses a page with no single-column reading order, such as this one."),
        Case("pdf_prose_to_txt", "documents", f"Single-column PDF to plain text ({size})", [prose_pdf], {
            "iqleb": iqleb(paths, text), "pdftotext": pdftotext(),
            "filee": filee(paths, "txt"),
        }, check),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "pandoc", "libreoffice", "pdftotext", "filee", "rustyfiles"])
