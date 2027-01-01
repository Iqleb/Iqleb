import hashlib
import io
import random
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

from harness import Case

from .common import SEVENZIP, command, common_versions, filee, generate, iqleb

FILES = 40
BYTES = 2 * 1024 * 1024
WORDS = "amount city status order customer closed open pending vienna graz linz 2026 total".split()


def payloads():
    chooser = random.Random(1337)
    for index in range(FILES):
        if index % 4 == 3:
            yield f"data/blob{index:02}.bin", chooser.randbytes(BYTES)
        else:
            lines = io.StringIO()
            while lines.tell() < BYTES:
                lines.write(",".join(chooser.choice(WORDS) for _ in range(8)) + f",{chooser.randrange(10**6)}\n")
            yield f"data/table{index:02}.csv", lines.getvalue().encode()


def make_zip(target):
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for name, data in payloads():
            archive.writestr(name, data)


def make_tar(target, mode="w"):
    options = {"compresslevel": 6} if mode == "w:gz" else {}
    with tarfile.open(target, mode, **options) as archive:
        for name, data in payloads():
            entry = tarfile.TarInfo(name)
            entry.size = len(data)
            archive.addfile(entry, io.BytesIO(data))


EXPECTED = {}


def expected():
    if not EXPECTED:
        EXPECTED.update({name: hashlib.sha256(data).hexdigest() for name, data in payloads()})
    return EXPECTED


def check(path):
    with tempfile.TemporaryDirectory(dir=path.parent) as directory:
        subprocess.run([SEVENZIP, "x", "-y", f"-o{directory}", path], check=True, capture_output=True)
        root = Path(directory)
        if path.name.endswith(".tar.gz"):
            root = root / "inner"
            with tarfile.open(next(Path(directory).iterdir())) as archive:
                archive.extractall(root, filter="data")
        found = {}
        for item in root.rglob("*"):
            if item.is_file() and "data" in item.parts:
                name = "/".join(item.parts[item.parts.index("data"):])
                found[name] = hashlib.sha256(item.read_bytes()).hexdigest()
    if found != expected():
        raise ValueError(f"{len(found)} of {FILES} entries, contents differ")
    return f"all {FILES} entries identical"


def check_tar_zst(path):
    with tempfile.TemporaryDirectory(dir=path.parent) as directory:
        plain = Path(directory) / "all.tar"
        subprocess.run(["zstd", "-q", "-d", "-f", path, "-o", plain], check=True)
        return check(plain)


def repack(suffix, create):
    script = (
        'set -e; work="$(mktemp -d -p "$(dirname "$2")")"; '
        f'{SEVENZIP} x -y -bd -o"$work" "$1" >/dev/null; cd "$work"; {create}; cd /; rm -r "$work"'
    )
    return command(suffix, lambda s, o: ["/bin/bash", "-c", script, "repack", s, o])


def from_tarball(suffix, create):
    script = (
        'set -e; work="$(mktemp -d -p "$(dirname "$2")")"; '
        f'/usr/bin/tar -xf "$1" -C "$work"; cd "$work"; {create}; cd /; rm -r "$work"'
    )
    return command(suffix, lambda s, o: ["/bin/bash", "-c", script, "repack", s, o])


def seven(kind):
    return f'{SEVENZIP} a {kind} -y -bd "$2" data >/dev/null'


def cases(corpus, paths):
    packed = generate(corpus / "mixed.zip", make_zip)
    plain = generate(corpus / "mixed.tar", make_tar)
    squeezed = generate(corpus / "mixed.tar.gz", lambda t: make_tar(t, "w:gz"))
    size = f"{FILES} files, {FILES * BYTES // 1024 // 1024} MiB"
    tar_gz = 'tar -cf - data | gzip -6 > "$2"'
    return [
        Case("zip_to_targz", "archives", f"ZIP to TAR.GZ, level 6 ({size})", [packed], {
            "iqleb": iqleb(paths, "tar.gz"),
            "7zip+tar+gzip": repack("tar.gz", tar_gz),
            "7zip+tar+pigz": repack("tar.gz", 'tar -cf - data | pigz -6 > "$2"'),
            "filee": filee(paths, "tar.gz"),
        }, check),
        Case("targz_to_zip", "archives", f"TAR.GZ to ZIP, level 6 ({size})", [squeezed], {
            "iqleb": iqleb(paths, "zip"),
            "tar+7zip": from_tarball("zip", seven("-tzip -mx=3")),
            "tar+zip": from_tarball("zip", '/usr/bin/zip -q -6 -r "$2" data'),
            "filee": filee(paths, "zip"),
        }, check, "7-Zip's Deflate levels are not zlib's; -mx=3 is its closest effort to level 6. Compare output size."),
        Case("zip_to_7z", "archives", f"ZIP to 7z ({size})", [packed], {
            "iqleb": iqleb(paths, "7z"),
            "7zip": repack("7z", seven("-t7z")),
            "filee": filee(paths, "7z"),
        }, check, "Compression settings differ between 7z writers; compare time together with output size."),
        Case("tar_to_tarzst", "archives", f"TAR to TAR.ZST, level 3 ({size})", [plain], {
            "iqleb": iqleb(paths, "tar.zst"),
            "zstd": command("tar.zst", lambda s, o: ["/usr/bin/zstd", "-q", "-3", s, "-o", o]),
        }, check_tar_zst, "zstd compresses the TAR stream as it is; Iqleb reads the entries and writes a new TAR."),
        Case("zip_to_tar", "archives", f"ZIP to TAR ({size})", [packed], {
            "iqleb": iqleb(paths, "tar"),
            "7zip+tar": repack("tar", 'tar -cf "$2" data'),
            "filee": filee(paths, "tar"),
        }, check),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "7zip", "filee"])
