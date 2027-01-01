import argparse
import json
import re
import subprocess
from pathlib import Path

NOT_EQUIVALENT = ("LOSSY", "RE-ENCODED")
MODE_TITLES = {"default": "all cores", "single": "one core"}
REPO = Path(__file__).resolve().parent.parent.parent


def seconds(value):
    if value is None:
        return "–"
    return f"{value * 1000:.0f} ms" if value < 1 else f"{value:.2f} s"


def size(value):
    if value is None:
        return "–"
    if value < 1024 * 1024:
        return f"{value / 1024:.0f} KiB"
    return f"{value / 1024 / 1024:.1f} MiB"


def comparable(result):
    return result.get("status") == "ok" and not result.get("detail", "").startswith(NOT_EQUIVALENT)


def ratio(result, base):
    if not comparable(result) or not comparable(base or {}):
        return "–"
    return f"{result['median_s'] / base['median_s']:.2f}x"


def rows_from_repo(report):
    cases = {}
    for row in report["workloads"]:
        if row.get("status") == "skip":
            continue
        case = cases.setdefault(row["id"], {})
        modes = case.setdefault(row["threads_mode"], {})
        ok = row.get("status") == "ok"
        summary = row.get("summary") or {}
        modes[row["tool"]] = {
            "status": "ok" if ok else row.get("status"),
            "detail": (row.get("validation") or {}).get("details", ""),
            "median_s": summary["median_wall_ms"] / 1000 if ok else None,
            "peak_rss_bytes": summary.get("peak_rss_max_bytes"),
            "output_bytes": summary.get("output_bytes"),
        }
    return [
        {"id": name, "family": "large tabular", "title": name.replace("_", " "), "note": "", "modes": modes}
        for name, modes in cases.items()
    ]


def merged(reports):
    first = reports[0]
    for other in reports[1:]:
        if (other["commit"], other["host"]) != (first["commit"], first["host"]):
            raise ValueError("results come from different commits or machines")
    return {
        **first,
        "versions": {name: version for report in reports for name, version in report["versions"].items()},
        "cases": [case for report in reports for case in report["cases"]],
    }


NOTES = {"ods_to_csv": "Filee stops here at its own safety limit: content.xml is over 256 MB unpacked."}
DIFFERENT_WORK = ("stl_to_obj", "ttf_to_woff2", "mp3_to_wav")
VERSION_NAMES = {"assimp": "Assimp 5.3.1"}


VERSION_NOISE = r"^Version: |^\S+:\s+|( :)? Copyright.*| https://.*| [0-9a-f]{40}| 420\(.*"


def short_version(name, version):
    if name == "qsv":
        return " ".join(version.split()[:2])
    return VERSION_NAMES.get(name) or re.sub(VERSION_NOISE, "", version)


def publication(companion, repo):
    cases = companion["cases"]
    versions = {name: short_version(name, version) for name, version in companion["versions"].items()}
    if repo:
        check_provenance(companion, repo)
        cases = rows_from_repo(repo) + cases
        for name, item in repo["tools"].items():
            if item["status"] != "available":
                continue
            version = short_version(name, item["version"])
            if versions.get(name, version) != version:
                name = f"{name} (large tabular)"
            versions[name] = version
    cases = [{
        **case,
        "note": case["note"] or NOTES.get(case["id"], ""),
        "different_work": case["id"] in DIFFERENT_WORK,
    } for case in cases]
    return {**companion, "versions": versions, "cases": cases}


def website(data):
    kept = ("status", "detail", "median_s", "peak_rss_bytes", "output_bytes")
    host = ("cpu", "logical_cpus", "memory_bytes", "system")
    return {
        "commit": data["commit"],
        "host": {key: data["host"][key] for key in host},
        "iterations": data["iterations"],
        "versions": data["versions"],
        "cases": [{
            **{key: case[key] for key in ("id", "family", "title", "note", "different_work")},
            "modes": {
                mode: {tool: {key: result.get(key) for key in kept} for tool, result in tools.items()}
                for mode, tools in case["modes"].items()
            },
        } for case in data["cases"]],
    }


def method(companion):
    return [
        "## How to read this",
        "",
        f"- Each time is the median wall-clock time of one whole process run, start-up included, with a warm file cache. Comparison cases use {companion.get('iterations', 'several')} timed runs.",
        "- A ratio above 1.00x means the tool took longer than Iqleb.",
        "- Peak memory is the largest single process, not the sum of a tool and its helpers.",
        "- In the comparison cases, one core pins every tool to one CPU. The large tabular rows come from `cargo xtask bench`, which limits each tool's thread settings and does not pin the CPU.",
        "- A tool is timed only after its output passed a check of counts, contents or pixels, not of full fidelity.",
        "- Rows marked LOSSY or RE-ENCODED did different work and are never ranked.",
        f"- A speed win in {', '.join(DIFFERENT_WORK)} is not counted: Iqleb did less or different work there.",
        "- Writers differ in compression and types, so read times together with output size.",
        "- Linux only. Iqleb and Filee target Windows first; the Linux builds of Filee and RustyFiles are a preview and a beta port.",
        "",
    ]


def same_product(first, second):
    if first == second:
        return True
    paths = [".", ":(exclude)tools", ":(exclude)docs"]
    command = ["git", "-C", str(REPO), "diff", "--quiet", first, second, "--", *paths]
    return subprocess.run(command, capture_output=True).returncode == 0


def check_provenance(companion, repo):
    host = repo["host"]
    same_machine = (companion["host"]["cpu"], companion["host"]["logical_cpus"]) == (host["cpu_model"], host["logical_cpus"])
    if not same_machine or not same_product(companion["commit"], repo["git"]["commit"]):
        raise ValueError("the cargo xtask bench results come from a different commit or machine")


def outcome(result):
    detail = result.get("detail", "")
    if result.get("status") != "ok":
        detail = f"{str(result.get('status')).replace('_', ' ').upper()}: {detail}"
    return " ".join(detail.split()).replace("|", "\\|")[:140]


def table(case):
    modes = [mode for mode in ("default", "single") if mode in case["modes"]]
    tools = list(dict.fromkeys(tool for mode in modes for tool in case["modes"][mode]))
    header = ["Tool"]
    for mode in modes:
        title = MODE_TITLES[mode]
        header += [f"Time ({title})", f"vs Iqleb ({title})", f"Peak memory ({title})"]
    header += ["Output", "Result"]
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    for tool in sorted(tools, key=lambda name: (name != "iqleb", name)):
        cells = [f"**{tool}**" if tool == "iqleb" else tool]
        last = {}
        for mode in modes:
            result = case["modes"][mode].get(tool, {})
            last = result or last
            ok = result.get("status") == "ok"
            cells += [
                seconds(result.get("median_s")) if ok else "–",
                ratio(result, case["modes"][mode].get("iqleb")),
                size(result.get("peak_rss_bytes")) if ok else "–",
            ]
        found = {mode: outcome(case["modes"][mode][tool]) for mode in modes if tool in case["modes"][mode]}
        detail = next(iter(found.values()), "")
        if len(set(found.values())) > 1:
            detail = "; ".join(f"{MODE_TITLES[mode]}: {text}" for mode, text in found.items())
        cells += [size(last.get("output_bytes")), detail]
        lines.append("| " + " | ".join(cells) + " |")
    return lines


def standings(cases, mode):
    tally = {"fastest": [], "slower": [], "alone": []}
    for case in cases:
        results = case["modes"].get(mode, {})
        base = results.get("iqleb")
        if not base or not comparable(base):
            continue
        others = {name: item for name, item in results.items() if name != "iqleb" and comparable(item)}
        if not others:
            tally["alone"].append((case["id"], None, None))
            continue
        name, best = min(others.items(), key=lambda pair: pair[1]["median_s"])
        factor = best["median_s"] / base["median_s"]
        if factor >= 1 and case.get("different_work"):
            continue
        tally["fastest" if factor >= 1 else "slower"].append((case["id"], name, factor))
    return tally


def summary(cases, mode):
    tally = standings(cases, mode)
    lines = [
        f"### Summary, {MODE_TITLES[mode]}",
        "",
        f"Iqleb was fastest in {len(tally['fastest'])} of {len(tally['fastest']) + len(tally['slower'])} compared conversions.",
        "",
        "Conversions where another tool was faster:",
        "",
        "| Conversion | Fastest tool | Iqleb time relative to it |",
        "|---|---|---|",
    ]
    lines += [f"| {case} | {name} | {1 / factor:.2f}x |" for case, name, factor in tally["slower"]]
    memory = []
    for case in cases:
        results = case["modes"].get(mode, {})
        base = results.get("iqleb")
        if not base or not comparable(base):
            continue
        lighter = [
            (item["peak_rss_bytes"], name) for name, item in results.items()
            if name != "iqleb" and comparable(item) and item["peak_rss_bytes"] < base["peak_rss_bytes"]
        ]
        if lighter:
            least, name = min(lighter)
            memory.append(f"| {case['id']} | {name} | {size(least)} | {size(base['peak_rss_bytes'])} |")
    lines += ["", "Conversions where another tool used less memory:", "",
              "| Conversion | Tool | Its peak | Iqleb peak |", "|---|---|---|---|", *memory, ""]
    smaller = []
    for case in cases:
        results = case["modes"].get(mode, {})
        base = results.get("iqleb")
        if not base or not comparable(base) or not base.get("output_bytes"):
            continue
        tighter = [
            (item["output_bytes"], name) for name, item in results.items()
            if name != "iqleb" and comparable(item) and 0 < (item.get("output_bytes") or 0) < 0.9 * base["output_bytes"]
        ]
        if tighter:
            least, name = min(tighter)
            smaller.append(f"| {case['id']} | {name} | {size(least)} | {size(base['output_bytes'])} |")
    missing = []
    for case in cases:
        results = case["modes"].get(mode, {})
        able = [name for name, item in results.items() if name != "iqleb" and comparable(item)]
        if "iqleb" in results and results["iqleb"].get("status") != "ok" and able:
            missing.append(f"| {case['id']} | {', '.join(able)} |")
    lines += ["Conversions Iqleb refused or failed that another tool completed:", "",
              "| Conversion | Completed by |", "|---|---|", *missing, ""]
    lines += ["Conversions where another tool wrote a file more than 10% smaller:", "",
              "| Conversion | Tool | Its output | Iqleb output |", "|---|---|---|---|", *smaller, ""]
    return lines


def render(data):
    cases = data["cases"]
    host = data["host"]
    lines = [
        "# Iqleb benchmark results",
        "",
        f"Commit `{data['commit'][:12]}`. {host['cpu']}, {host['logical_cpus']} logical CPUs, "
        f"{host['memory_bytes'] / 2**30:.0f} GiB RAM, {host['system']}.",
        "",
    ]
    lines += method(data)
    for mode in ("default", "single"):
        lines += summary(cases, mode)
    lines += ["## Tool versions", "", "| Tool | Version |", "|---|---|"]
    lines += [f"| {name} | {version} |" for name, version in sorted(data["versions"].items())]
    for family in dict.fromkeys(case["family"] for case in cases):
        lines += ["", f"## {family.capitalize()}"]
        for case in cases:
            if case["family"] == family:
                lines += ["", f"### {case['title']}", "", f"`{case['id']}`", ""]
                if case["note"]:
                    lines += [case["note"], ""]
                lines += table(case)
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(prog="report.py")
    parser.add_argument("--companion", type=Path, nargs="+", required=True)
    parser.add_argument("--repo", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--website", type=Path)
    options = parser.parse_args(argv)
    companion = merged([json.loads(path.read_text()) for path in options.companion])
    repo = json.loads(options.repo.read_text()) if options.repo else None
    data = publication(companion, repo)
    options.output.write_text(render(data))
    if options.website:
        options.website.write_text(json.dumps(website(data), indent=1) + "\n")


if __name__ == "__main__":
    main()
