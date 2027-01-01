import argparse
import hashlib
import importlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
FAMILIES = ("tabular", "images", "documents", "media", "captions", "archives", "assets", "startup")


@dataclass
class Plan:
    argv: list
    output: Path
    stdout: Path | None = None
    env: dict = field(default_factory=dict)


@dataclass
class Case:
    id: str
    family: str
    title: str
    inputs: list
    tools: dict
    check: object
    note: str = ""


def tool_paths():
    defaults = {
        "iqleb": str(REPO / "target/release/iqleb"),
        "filee": "/opt/bench/filee/filee",
        "rustyfiles": "/opt/bench/rustyfiles/rustyfiles",
        "bench_python": "/opt/bench-venv/bin/python3",
    }
    return {
        name: os.environ.get(f"COMPARE_{name.upper()}", path)
        for name, path in defaults.items()
    }


def build_measure(work):
    binary = work / "measure"
    source = HERE / "measure.c"
    if not binary.exists() or binary.stat().st_mtime < source.stat().st_mtime:
        subprocess.run(["gcc", "-O2", "-o", str(binary), str(source)], check=True)
    return binary


def stage(inputs, directory):
    staged = []
    for source in inputs:
        target = directory / Path(source).name
        try:
            os.link(source, target)
        except OSError:
            shutil.copy2(source, target)
        staged.append(target)
    return staged


def output_bytes(path):
    path = Path(path)
    if path.is_dir():
        found = [item.stat() for item in path.rglob("*") if item.is_file()]
        return sum(item.st_size for item in found if item.st_nlink == 1)
    return path.stat().st_size


def run_once(measure, case, planner, run_dir, single, timeout):
    shutil.rmtree(run_dir, ignore_errors=True)
    (run_dir / "in").mkdir(parents=True)
    (run_dir / "out").mkdir()
    staged = stage(case.inputs, run_dir / "in")
    plan = planner(staged, run_dir / "out")
    argv = [str(part) for part in plan.argv]
    if single:
        argv = ["taskset", "-c", "0", *argv]
    stdout = plan.stdout or run_dir / "stdout.txt"
    report = run_dir / "report.json"
    errors = run_dir / "stderr.txt"
    env = {**os.environ, **plan.env}
    env.pop("AI_AGENT", None)
    with open(errors, "wb") as stderr:
        subprocess.run(
            [str(measure), str(report), str(timeout), str(stdout), *argv],
            stderr=stderr,
            env=env,
            cwd=run_dir / "out",
            check=True,
        )
    sample = json.loads(report.read_text())
    sample["argv"] = argv
    sample["output"] = plan.output
    sample["stderr"] = errors.read_text(errors="replace")[-600:]
    return sample


def failure_of(sample):
    if sample["timed_out"]:
        return "timed out"
    if sample["exit"] != 0:
        return f"exit {sample['exit']}: {sample['stderr'].strip()[-300:]}"
    output = Path(sample["output"])
    if not output.exists() or output_bytes(output) == 0:
        return f"no output: {sample['stderr'].strip()[-300:]}"
    return None


def verdict(case, sample):
    failure = failure_of(sample)
    if failure:
        return "failed", failure
    try:
        return "ok", str(case.check(Path(sample["output"])))
    except Exception as error:
        return "wrong_output", f"{type(error).__name__}: {error}"[:400]


def summarize(samples):
    walls = [sample["wall_s"] for sample in samples]
    return {
        "median_s": statistics.median(walls),
        "min_s": min(walls),
        "max_s": max(walls),
        "samples_s": walls,
        "median_cpu_s": statistics.median(sample["cpu_s"] for sample in samples),
        "peak_rss_bytes": max(sample["peak_rss_bytes"] for sample in samples),
    }


def run_case(measure, case, work, mode, iterations, timeout):
    single = mode == "single"
    results, ready = {}, []
    for name, planner in case.tools.items():
        run_dir = work / "runs" / case.id / mode / name
        sample = run_once(measure, case, planner, run_dir, single, timeout)
        status, detail = verdict(case, sample)
        command = " ".join(sample["argv"]).replace(str(run_dir), "$RUN")
        results[name] = {"status": status, "detail": detail, "command": command}
        if status == "ok":
            results[name]["output_bytes"] = output_bytes(sample["output"])
            ready.append(name)
        print(f"  {case.id} [{mode}] {name}: {status} {detail[:160]}", flush=True)
    samples = {name: [] for name in ready}
    for round_index in range(iterations):
        order = ready[round_index % len(ready):] + ready[: round_index % len(ready)] if ready else []
        for name in order:
            run_dir = work / "runs" / case.id / mode / name
            sample = run_once(measure, case, case.tools[name], run_dir, single, timeout)
            failure = failure_of(sample)
            if failure:
                results[name].update(status="failed", detail=f"timed run: {failure}")
            else:
                samples[name].append(sample)
    for name, taken in samples.items():
        if results[name]["status"] == "ok":
            results[name].update(summarize(taken))
    shutil.rmtree(work / "runs" / case.id, ignore_errors=True)
    return results


def first_line(argv, env=None):
    try:
        done = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=60,
            stdin=subprocess.DEVNULL,
            env={**os.environ, **(env or {})},
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"unavailable: {error}"
    lines = (done.stdout or done.stderr).strip().splitlines()
    return lines[0][:200] if lines else "unknown"


def host():
    model = "unknown"
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            model = line.split(":", 1)[1].strip()
            break
    memory = int(Path("/proc/meminfo").read_text().split()[1]) * 1024
    return {
        "cpu": model,
        "logical_cpus": os.cpu_count(),
        "memory_bytes": memory,
        "kernel": platform.release(),
        "system": platform.platform(),
    }


def load_cases(families, corpus):
    sys.path.insert(0, str(HERE))
    cases, versions = [], {}
    for family in families:
        module = importlib.import_module(f"families.{family}")
        directory = corpus / family
        directory.mkdir(parents=True, exist_ok=True)
        cases.extend(module.cases(directory, tool_paths()))
        versions.update(module.versions(tool_paths()))
    return cases, versions


def digest(path):
    hasher = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            hasher.update(block)
    return hasher.hexdigest()


def arguments(argv=None):
    parser = argparse.ArgumentParser(prog="harness.py")
    parser.add_argument("--work", type=Path, default=REPO / "target/compare-bench")
    parser.add_argument("--families", default=",".join(FAMILIES))
    parser.add_argument("--cases", default="")
    parser.add_argument("--modes", default="default,single")
    parser.add_argument("--iterations", type=int, default=5)
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--output", type=Path)
    return parser.parse_args(argv)


def main(argv=None):
    options = arguments(argv)
    work = options.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    measure = build_measure(work)
    cases, versions = load_cases(options.families.split(","), work / "corpus")
    if options.cases:
        wanted = options.cases.split(",")
        cases = [case for case in cases if case.id in wanted]
    output = options.output or work / "results.json"
    report = {
        "started_unix": int(time.time()),
        "host": host(),
        "commit": first_line(["git", "-C", str(REPO), "rev-parse", "HEAD"]),
        "iterations": options.iterations,
        "versions": versions,
        "cases": [],
    }
    for case in cases:
        entry = {
            "id": case.id,
            "family": case.family,
            "title": case.title,
            "note": case.note,
            "inputs": [
                {"name": Path(path).name, "bytes": Path(path).stat().st_size, "sha256": digest(path)}
                for path in case.inputs
            ],
            "modes": {},
        }
        for mode in options.modes.split(","):
            entry["modes"][mode] = run_case(
                measure, case, work, mode, options.iterations, options.timeout
            )
        report["cases"].append(entry)
        output.write_text(json.dumps(report, indent=1))
    print(f"wrote {output}")


if __name__ == "__main__":
    sys.modules.setdefault("harness", sys.modules[__name__])
    main()
