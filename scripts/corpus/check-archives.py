import argparse
import datetime
import hashlib
import os
import pathlib
import random
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

SECOND = 1_000_000_000
TIME = 1_600_000_001 * SECOND + 123_456_700
LONG = "/".join(["folder-" + letter * 40 for letter in "abcdefg"]) + "/deep.txt"
ENVIRONMENT = {**os.environ, "TZ": "UTC", "LC_ALL": "C.UTF-8"}
TAR_FILTERS = {"tar": [], "tar.gz": ["gzip", "-n"], "tar.zst": ["zstd", "-q"], "tar.xz": ["xz"], "tar.bz2": ["bzip2"]}
ARCHIVES = ("zip", "tar", "tar.gz", "tar.zst", "tar.xz", "tar.bz2", "7z")
IMAGE_TARGETS = ("zip", "tar", "tar.gz", "7z")
STREAM_TARGETS = ("zip", "tar", "7z")
FOLDERS_AFTER_FILES = "bsdtar.7z"
KEEPS_LINK_TIMES = ("tar", "bsdtar", "unar")
STREAMS = {
    "gz": (["gzip", "-c"], ["pigz", "-c"]),
    "zst": (["zstd", "-q", "-c"], ["zstd", "-q", "-19", "--long=27", "-c"]),
    "xz": (["xz", "-c"], ["xz", "-T2", "-9", "-c"]),
    "bz2": (["bzip2", "-c"], ["7z", "a", "-tbzip2", "-si", "-so", "x"]),
    "lz4": (["lz4", "-c"], ["lz4", "-9", "-BD", "-c"]),
}
DECODERS = {"gz": "gzip", "zst": "zstd", "xz": "xz", "bz2": "bzip2", "lz4": "lz4"}
VERSIONS = {
    "zip": ["zip", "-v"], "unzip": ["unzip", "-v"], "7z": ["7z", "i"], "bsdtar": ["bsdtar", "--version"], "tar": ["tar", "--version"],
    "gzip": ["gzip", "--version"], "pigz": ["pigz", "--version"], "zstd": ["zstd", "--version"], "xz": ["xz", "--version"],
    "bzip2": ["bzip2", "--help"], "lz4": ["lz4", "--version"], "gcab": ["gcab", "--version"],
    "xorriso": ["xorriso", "--version"], "unar": ["unar", "--version"],
}


def run(command, cwd=None, data=None):
    feed = {"input": data} if data is not None else {"stdin": subprocess.DEVNULL}
    done = subprocess.run([str(part) for part in command], cwd=cwd, capture_output=True, env=ENVIRONMENT, timeout=300, **feed)
    if done.returncode != 0:
        raise ValueError(f"{command[0]} exits {done.returncode}: {done.stderr.decode(errors='replace')[-400:]}")
    return done.stdout


def version(command):
    done = subprocess.run(command, capture_output=True, env=ENVIRONMENT, stdin=subprocess.DEVNULL, timeout=60)
    lines = [line.strip() for line in (done.stdout + done.stderr).decode(errors="replace").splitlines()]
    return next(line for line in lines if any(letter.isdigit() for letter in line) and "opyright" not in line)


def tree(folder, links):
    noise = random.Random(7).randbytes(300_000)
    files = {
        "docs/readme.txt": b"hello archive line\n" * 5000,
        "docs/empty.txt": b"",
        "bin/noise.bin": noise,
        "bin/run.sh": b"#!/bin/sh\nexit 0\n",
        "\u0645\u0644\u0641/\u65e5\u672c \u00fc.txt": "\u0645\u0631\u062d\u0628\u0627\n".encode(),
        LONG: b"deep\n",
    }
    for name, body in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(body)
        path.chmod(0o755 if name.endswith(".sh") else 0o640)
    (folder / "empty-folder").mkdir()
    if links:
        (folder / "docs/link").symlink_to("readme.txt")
        os.link(folder / "docs/readme.txt", folder / "docs/same.txt")
    for path in sorted(folder.rglob("*"), reverse=True):
        os.utime(path, ns=(TIME, TIME), follow_symlinks=False)


def snapshot(folder):
    seen = {}
    for path in folder.rglob("*"):
        info = path.lstat()
        name = str(path.relative_to(folder))
        if stat.S_ISLNK(info.st_mode):
            seen[name] = ("link", os.readlink(path), 0, info.st_mtime_ns)
        elif stat.S_ISDIR(info.st_mode):
            seen[name] = ("folder", "", info.st_mode & 0o777, info.st_mtime_ns)
        else:
            seen[name] = ("file", hashlib.sha256(path.read_bytes()).hexdigest(), info.st_mode & 0o777, info.st_mtime_ns)
    return seen


def differences(want, got, modes, resolution, timed):
    found = [f"missing {name}" for name in want.keys() - got.keys()] + [f"unexpected {name}" for name in got.keys() - want.keys()]
    for name in want.keys() & got.keys():
        kind, body, mode, time = want[name]
        if got[name][:2] != (kind, body):
            found.append(f"{name}: {got[name][:2]} instead of {(kind, body)}")
        if modes and kind != "link" and got[name][2] != mode:
            found.append(f"{name}: mode {got[name][2]:o} instead of {mode:o}")
        if kind in timed and abs(got[name][3] - time) >= resolution:
            found.append(f"{name}: time {got[name][3]} instead of {time}")
    return found


def python_zip(folder, out):
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(folder.rglob("*")):
            archive.write(path, path.relative_to(folder))


def sources(plain, linked, out):
    names = sorted(path.name for path in plain.iterdir())
    both = sorted(path.name for path in linked.iterdir())
    made = []

    def add(label, kind, folder, command, modes, resolution):
        path = out / f"{label}.{kind}"
        command(path)
        made.append((path, kind, folder, modes, resolution))

    add("info-zip", "zip", plain, lambda p: run(["zip", "-q", "-r", p, *names], plain), True, SECOND)
    add("7-zip", "zip", plain, lambda p: run(["7z", "a", "-tzip", p, *names], plain), True, 2 * SECOND)
    add("bsdtar", "zip", plain, lambda p: run(["bsdtar", "--format", "zip", "-cf", p, *names], plain), True, SECOND)
    add("python", "zip", plain, lambda p: python_zip(plain, p), True, 2 * SECOND)
    for style, resolution in (("gnu", SECOND), ("pax", 1)):
        add(f"gnu-tar-{style}", "tar", linked, lambda p: run(["tar", f"--format={style}", "-cf", p, *both], linked), True, resolution)
    add("bsdtar-pax", "tar", linked, lambda p: run(["bsdtar", "--format", "pax", "-cf", p, *both], linked), True, 1)
    for kind, command in TAR_FILTERS.items():
        if command:
            add("gnu-tar", kind, linked, lambda p: run(["tar", "-I", " ".join(command), "--format=pax", "-cf", p, *both], linked), True, 1)
    for label, options in (("7-zip-lzma2", []), ("7-zip-bcj-lzma", ["-m0=bcj", "-m1=lzma"]), ("7-zip-files", ["-ms=off", "-mx1"])):
        add(label, "7z", plain, lambda p: run(["7z", "a", *options, p, *names], plain), True, 100)
    add("bsdtar", "7z", plain, lambda p: run(["bsdtar", "--format", "7zip", "-cf", p, *names], plain), True, 100)
    files = sorted(str(path.relative_to(plain)) for path in plain.rglob("*") if path.is_file() and path.name != "deep.txt")
    add("gcab", "cab", plain, lambda p: run(["gcab", "-c", "-z", p, *files], plain), False, 2 * SECOND)
    add("xorriso", "iso", plain, lambda p: run(["xorriso", "-as", "mkisofs", "-quiet", "-R", "-J", "-joliet-long", "-o", p, plain]), True, SECOND)
    return made


def readers(kind):
    if kind == "zip":
        return {
            "unzip": lambda a, d: run(["unzip", "-q", a, "-d", d]),
            "7z": lambda a, d: run(["7z", "x", f"-o{d}", a]),
            "bsdtar": lambda a, d: run(["bsdtar", "-xpf", a, "-C", d]),
            "unar": lambda a, d: run(["unar", "-q", "-D", "-o", d, a]),
        }
    if kind == "7z":
        return {
            "7z": lambda a, d: run(["7z", "x", "-snld", f"-o{d}", a]),
            "bsdtar": lambda a, d: run(["bsdtar", "-xpf", a, "-C", d]),
        }
    return {
        "tar": lambda a, d: run(["tar", "--delay-directory-restore", "-xpf", a, "-C", d]),
        "bsdtar": lambda a, d: run(["bsdtar", "-xpf", a, "-C", d]),
    }


def convert(binary, source, kind, out):
    before = source.read_bytes()
    done = subprocess.run([binary, "convert", str(source), "--to", kind, "-o", str(out)], capture_output=True, text=True, stdin=subprocess.DEVNULL, env=ENVIRONMENT, timeout=300)
    if done.returncode != 0:
        raise ValueError(f"exit {done.returncode}: {done.stderr.strip()}")
    if source.read_bytes() != before:
        raise ValueError("the source changed")
    return [line for line in done.stderr.splitlines() if line.startswith("note:")]


def main():
    parser = argparse.ArgumentParser(description="Check archive conversions against independent programs.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    os.umask(0o022)
    print(datetime.date.today())
    for name, command in VERSIONS.items():
        print(f"{name}: {version(command)}")
    checks, problems = 0, []

    def report(label, found):
        nonlocal checks
        checks += 1
        print(f"{'DIFF' if found else 'PASS':5} {label}")
        problems.extend(f"{label}: {problem}" for problem in found)

    with tempfile.TemporaryDirectory() as temporary:
        base = pathlib.Path(temporary).resolve()
        plain, linked, made, work = (base / name for name in ("plain", "linked", "made", "work"))
        for folder in (plain, linked, made, work):
            folder.mkdir()
        tree(plain, False)
        tree(linked, True)
        for source, kind, folder, modes, resolution in sources(plain, linked, made):
            want = snapshot(folder)
            if kind == "cab":
                want = {name: entry for name, entry in want.items() if entry[0] == "file" and name != LONG}
            for target in IMAGE_TARGETS if kind in ("cab", "iso") else ARCHIVES:
                if target == kind:
                    continue
                out = work / f"out.{target}"
                out.unlink(missing_ok=True)
                label = f"{source.name} to {target}"
                try:
                    notes = convert(binary, source, target, out)
                except ValueError as error:
                    report(label, [str(error)])
                    continue
                for name, extract in readers(target).items():
                    folder_out = work / "seen"
                    folder_out.mkdir()
                    try:
                        extract(out, folder_out)
                        got = snapshot(folder_out)
                        if kind == "cab":
                            folders = {str(parent) for path in want for parent in pathlib.PurePath(path).parents} - {"."}
                            if folders != {path for path, entry in got.items() if entry[0] == "folder"}:
                                raise ValueError("the folders are not those of the files")
                            got = {path: entry for path, entry in got.items() if entry[0] == "file"}
                        limit = max(resolution, {"zip": 2 * SECOND, "7z": 100}.get(target, 1))
                        timed = {"file", "folder"} | ({"link"} if name in KEEPS_LINK_TIMES else set())
                        if (name, source.name) == ("unzip", FOLDERS_AFTER_FILES):
                            timed.remove("folder")
                        found = differences(want, got, modes, limit, timed)
                    except ValueError as error:
                        found = [str(error)]
                    shutil.rmtree(folder_out)
                    report(f"{label}, read by {name}" + "".join(f" [{note[6:]}]" for note in notes), found)
        body = (plain / "docs/readme.txt").read_bytes() + (plain / "bin/noise.bin").read_bytes()
        for kind, commands in STREAMS.items():
            for number, command in enumerate(commands):
                source = made / f"stream-{number}.bin.{kind}"
                source.write_bytes(run(command, data=body))
                for target in STREAM_TARGETS:
                    label = f"{' '.join(command)} to {target}"
                    try:
                        out = work / f"stream.{target}"
                        out.unlink(missing_ok=True)
                        convert(binary, source, target, out)
                        name = source.name.removesuffix(f".{kind}")
                        seen = run(["bsdtar", "-tf", out]).decode().splitlines(), run(["bsdtar", "-xOf", out])
                        report(label, [] if seen == ([name], body) else [f"names {seen[0]}, {len(seen[1])} bytes"])
                    except ValueError as error:
                        report(label, [str(error)])
        single = base / "single"
        single.mkdir()
        (single / "one.bin").write_bytes(body)
        for kind, command in (("zip", ["zip", "-q"]), ("tar", ["tar", "-cf"]), ("7z", ["7z", "a"])):
            source = made / f"one.{kind}"
            run([*command, source, "one.bin"], single)
            for target, decoder in DECODERS.items():
                label = f"one file in {kind} to {target}"
                out = work / f"one.bin.{target}"
                out.unlink(missing_ok=True)
                try:
                    convert(binary, source, target, out)
                    report(label, [] if run([decoder, "-d", "-c"], data=out.read_bytes()) == body else ["other bytes"])
                except ValueError as error:
                    report(label, [str(error)])
    print(f"{checks} checks, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
