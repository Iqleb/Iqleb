import argparse
import ast
import collections
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from html.parser import HTMLParser

VERSION = "0.23.2"
URL = "https://files.pythonhosted.org/packages/7b/23/ea3a45c92502f5ce03735e02bbd9ce2f140817a0768f728cfa7307f7acc5/docutils-0.23.2.tar.gz"
SHA256 = "fec9e0c783ddf63dd47727924e28382f5ba2ceae089eb68f150781cd8c4a8bee"
RULES = pathlib.Path(__file__).with_name("rst-differences.json")
TEST_DIRS = ("test/test_parsers/test_rst", "test/test_parsers/test_rst/test_directives")
INLINE = {"abbreviation", "acronym", "citation_reference", "emphasis", "footnote_reference", "inline", "literal", "math", "problematic", "reference", "strong", "subscript", "substitution_reference", "superscript", "target", "title_reference"}
UNSHOWN = {"system_message", "comment", "substitution_definition", "pending", "raw", "meta"}


def fetch(cache):
    archive = cache / f"docutils-{VERSION}.tar.gz"
    if not archive.exists():
        cache.mkdir(parents=True, exist_ok=True)
        part = archive.with_suffix(".part")
        with urllib.request.urlopen(URL, timeout=120) as response, part.open("wb") as out:
            shutil.copyfileobj(response, out)
        part.rename(archive)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if digest != SHA256:
        archive.unlink()
        raise SystemExit(f"{archive}: SHA-256 {digest} is not the pinned one; removed")
    return archive


def cases(archive):
    skipped = []
    found = []
    with tarfile.open(archive) as tar:
        for member in sorted(tar.getmembers(), key=lambda m: m.name):
            path = pathlib.PurePosixPath(member.name)
            folder = "/".join(path.parts[1:-1])
            if folder not in TEST_DIRS or not path.name.startswith("test_") or path.suffix != ".py":
                continue
            tree = ast.parse(tar.extractfile(member).read().decode("utf-8"))
            for node in tree.body:
                target = node.targets[0] if isinstance(node, ast.Assign) else None
                if not (isinstance(target, ast.Subscript) and getattr(target.value, "id", "") == "totest"):
                    continue
                group = f"{path.stem}/{ast.literal_eval(target.slice)}"
                for index, case in enumerate(node.value.elts):
                    try:
                        source, expected = ast.literal_eval(case)
                        if not (isinstance(source, str) and isinstance(expected, str)):
                            raise ValueError
                    except ValueError:
                        skipped.append(f"{group}[{index}]")
                        continue
                    found.append((f"{group}[{index}]", source, expected))
    return found, skipped


def doctree(pseudo_xml):
    root = {"tag": "root", "children": [], "depth": -1}
    stack = [root]
    for line in pseudo_xml.split("\n"):
        if not line:
            continue
        depth = (len(line) - len(line.lstrip(" "))) // 4
        while stack[-1]["depth"] >= depth:
            stack.pop()
        match = re.match(r"^ *<([A-Za-z_]+)(?: .*)?>$", line)
        if match:
            node = {"tag": match[1], "children": [], "depth": depth}
            stack[-1]["children"].append(node)
            stack.append(node)
        else:
            stack[-1]["children"].append(line[4 * len(stack) - 4:])
    return root


def walk(node):
    yield node
    for child in node["children"]:
        if isinstance(child, dict):
            yield from walk(child)


def text_of(node):
    elements = [child for child in node["children"] if isinstance(child, dict)]
    running = len(elements) < len(node["children"]) and all(child["tag"] in INLINE for child in elements)
    out = []
    previous_is_text = False
    for child in node["children"]:
        if isinstance(child, str):
            out.append(("\n" if previous_is_text else "") + child)
            previous_is_text = True
        elif child["tag"] not in UNSHOWN:
            out.append(text_of(child))
            previous_is_text = False
    return ("" if running else " ").join(out)


def expected_of(pseudo_xml):
    root = doctree(pseudo_xml)
    words = text_of(root).split()
    cells = [" ".join(text_of(node).split()) for node in walk(root) if node["tag"] == "entry"]
    tags = {node["tag"] for node in walk(root)}
    return words, cells, tags


class Page(HTMLParser):
    BLOCKS = {"p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td", "th", "pre", "div", "br", "tr", "table", "ul", "ol"}

    def __init__(self):
        super().__init__()
        self.inside = False
        self.text = []
        self.cells = []
        self.cell = None

    def handle_starttag(self, tag, attrs):
        if tag == "body":
            self.inside = True
        if tag in ("td", "th"):
            self.cell = []
        if tag in self.BLOCKS:
            self.handle_data(" ")

    def handle_endtag(self, tag):
        if tag in ("td", "th") and self.cell is not None:
            self.cells.append(" ".join("".join(self.cell).split()))
            self.cell = None
        if tag in self.BLOCKS:
            self.handle_data(" ")

    def handle_data(self, data):
        if self.inside:
            self.text.append(data)
            if self.cell is not None:
                self.cell.append(data)


def convert(binary, source, directory):
    path = directory / "case.rst"
    path.write_text(source, encoding="utf-8", newline="")
    out = directory / "case.html"
    out.unlink(missing_ok=True)
    run = subprocess.run(
        [binary, "convert", str(path), "--to", "html", "-o", str(out), "--json"],
        stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60, env={"PATH": "/usr/bin:/bin"},
    )
    crashed = run.returncode < 0 or run.returncode == 101 or "panicked" in run.stderr
    result = (json.loads(run.stdout or "{}").get("results") or [{}])[0]
    if run.returncode != 0:
        return {"refused": result.get("errorKind", "error"), "crashed": crashed}
    page = Page()
    page.feed(out.read_text(encoding="utf-8"))
    return {
        "words": "".join(page.text).split(),
        "cells": page.cells,
        "notes": [d["construct"] for d in (result.get("document") or {}).get("diagnostics", []) if d["construct"] != "document formatting"],
        "crashed": crashed,
    }


def judge(expected, got):
    words, cells, _ = expected_of(expected)
    if got["crashed"]:
        return "crashed"
    if "refused" in got:
        return "refused"
    if got["words"] == words and got["cells"] == cells:
        return "same"
    if got["notes"]:
        return "noted"
    return "different"


def settle(states, rules):
    listed = {name: rule["rule"] for rule in rules for name in rule["cases"]}
    counts = collections.Counter()
    accepted = collections.Counter()
    problems = []
    for name, state in states.items():
        if state == "different" and name in listed:
            counts["accepted"] += 1
            accepted[listed[name]] += 1
            continue
        counts[state] += 1
        if state in ("different", "crashed"):
            problems.append(f"{name}: {state} and not listed")
        elif name in listed:
            problems.append(f"{name}: listed under {listed[name]} but is {state}")
    problems += [f"{name}: listed but not a case" for name in listed if name not in states]
    return counts, accepted, problems


def main():
    parser = argparse.ArgumentParser(description="Compare the reStructuredText reader with the Docutils parser test cases.")
    parser.add_argument("binary")
    parser.add_argument("--cache", default=str(pathlib.Path.home() / ".cache" / "iqleb-corpus" / "docutils"))
    parser.add_argument("--show", help="print each case in this state")
    args = parser.parse_args()

    rules = json.loads(RULES.read_text(encoding="utf-8"))
    found, skipped = cases(fetch(pathlib.Path(args.cache)))
    states = {}
    with tempfile.TemporaryDirectory() as temporary:
        for name, source, expected in found:
            got = convert(str(pathlib.Path(args.binary).resolve()), source, pathlib.Path(temporary))
            states[name] = judge(expected, got)
            if args.show == states[name]:
                words, cells, tags = expected_of(expected)
                print(f"=== {name}\n{source}--- docutils: {words} {cells}\n--- iqleb: {got.get('words')} {got.get('cells')} {sorted(tags)}")
    counts, accepted, problems = settle(states, rules)
    print(f"docutils {VERSION}: {len(found)} cases, {len(skipped)} not literal and not run; " + ", ".join(f"{count} {state}" for state, count in sorted(counts.items())))
    for rule in rules:
        tail = f" (#{rule['issue']})" if "issue" in rule else ""
        print(f"{accepted[rule['rule']]:5} {rule['rule']}{tail}: {rule['reason']}")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
