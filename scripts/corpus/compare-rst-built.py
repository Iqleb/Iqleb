import argparse
import collections
import importlib.util
import json
import os
import pathlib
import subprocess
import sys
import tarfile
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
RULES = HERE / "rst-built-differences.json"


def load_base():
    spec = importlib.util.spec_from_file_location("compare_rst", HERE / "compare-rst.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DUMP = r"""
import importlib, json, sys, warnings
warnings.simplefilter("ignore")
sys.path.insert(0, sys.argv[1])
from docutils.core import publish_doctree
wanted = json.loads(sys.stdin.read())
results = {}
for folder, stem, group, index in wanted:
    modules = [importlib.import_module(entry.replace("/", ".") + "." + stem) for entry in folder]
    value = next(module.totest[group] for module in modules if group in module.totest)
    settings = {}
    if len(value) == 2 and isinstance(value[0], dict) and isinstance(value[1], list):
        settings, value = value
    case = value[index]
    name = f"{stem}/{group}[{index}]"
    if not (isinstance(case, (list, tuple)) and case and isinstance(case[0], str)):
        results[name] = None
        continue
    options = dict(settings, _disable_config=True, report_level=2, halt_level=5, warning_stream=False)
    try:
        tree = publish_doctree(case[0], source_path="test data", settings_overrides=options).pformat()
    except Exception as error:
        results[name] = {"source": case[0], "failed": type(error).__name__}
        continue
    results[name] = {"source": case[0], "expected": tree}
print(json.dumps(results))
"""


def dump(root, skipped, folders):
    wanted = []
    for name in skipped:
        stem, rest = name.split("/", 1)
        group, index = rest[:-1].rsplit("[", 1)
        wanted.append((folders[stem], stem, group, int(index)))
    run = subprocess.run(
        [sys.executable, "-I", "-c", DUMP, str(root)],
        input=json.dumps(wanted), capture_output=True, text=True, timeout=300, cwd=root,
    )
    if run.returncode != 0:
        raise SystemExit(run.stderr)
    return json.loads(run.stdout.splitlines()[-1])


def main():
    parser = argparse.ArgumentParser(description="Compare the reStructuredText reader with the Docutils cases built by Python code.")
    parser.add_argument("binary")
    parser.add_argument("--cache", default=str(pathlib.Path.home() / ".cache" / "iqleb-corpus" / "docutils"))
    parser.add_argument("--show", help="print each case in this state")
    args = parser.parse_args()

    base = load_base()
    import docutils

    if docutils.__version__ != base.VERSION:
        raise SystemExit(f"Docutils {base.VERSION} must be installed; found {docutils.__version__}")
    archive = base.fetch(pathlib.Path(args.cache))
    _, skipped = base.cases(archive)
    rules = json.loads(RULES.read_text(encoding="utf-8")) if RULES.exists() else []
    states = {}
    with tempfile.TemporaryDirectory() as temporary:
        work = pathlib.Path(temporary)
        with tarfile.open(archive) as tar:
            tar.extractall(work, filter="data")
        root = work / f"docutils-{base.VERSION}"
        folders = collections.defaultdict(list)
        for path in sorted(root.glob("test/test_parsers/test_rst/**/test_*.py")):
            folders[path.stem].append(str(path.parent.relative_to(root)).replace(os.sep, "/"))
        cases = dump(root, skipped, folders)
        case_dir = work / "case"
        case_dir.mkdir()
        for name, case in cases.items():
            if case is None:
                states[name] = "not-a-source"
                continue
            if "failed" in case:
                states[name] = "docutils-failed"
                continue
            got = base.convert(str(pathlib.Path(args.binary).resolve()), case["source"], case_dir)
            states[name] = base.judge(case["expected"], got)
            if args.show == states[name]:
                words, cells, tags = base.expected_of(case["expected"])
                print(f"=== {name}\n{case['source'][:1200]}--- docutils: {words[:80]} {cells[:20]}\n--- iqleb: {got.get('refused') or got.get('words', [])[:80]} {got.get('cells', [])[:20]} {sorted(tags)}")
    counts, accepted, problems = base.settle(states, rules)
    print(f"docutils {base.VERSION}: {len(skipped)} cases built by Python code; " + ", ".join(f"{count} {state}" for state, count in sorted(counts.items())))
    for rule in rules:
        tail = f" (#{rule['issue']})" if "issue" in rule else ""
        print(f"{accepted[rule['rule']]:5} {rule['rule']}{tail}: {rule['reason']}")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
