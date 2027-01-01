import argparse
import datetime
import importlib.metadata
import pathlib
import subprocess
import sys
import tempfile
import time

from fontTools.ttLib import TTCollection, TTFont

SYSTEM = pathlib.Path("/usr/share/fonts")
LATIN, ARABIC = "AVATAR fi ffl \u00c9t\u00e9 0123", "\u0627\u0644\u0633\u0644\u0627\u0645 \u0639\u0644\u064a\u0643\u0645"
FONTS = (
    ("opentype/cantarell/Cantarell-Regular.otf", LATIN),
    ("opentype/ebgaramond/EBGaramond12-Regular.otf", LATIN),
    ("opentype/stix-word/STIXMath-Regular.otf", "\u222b x\u00b2 \u2211 \u221e"),
    ("opentype/fonts-hosny-amiri/Amiri-Regular.ttf", ARABIC),
    ("opentype/fonts-hosny-amiri/AmiriQuranColored.ttf", ARABIC),
    ("truetype/dejavu/DejaVuSans.ttf", LATIN + ARABIC),
    ("truetype/liberation/LiberationSerif-Regular.ttf", LATIN),
    ("truetype/lato/Lato-Regular.ttf", LATIN),
    ("truetype/noto/NotoColorEmoji.ttf", "\U0001f600\U0001f1f8\U0001f1fe"),
    ("truetype/cascadia-code/CascadiaCode.ttf", "a -> b != c"),
)
COLLECTION = ("opentype/noto/NotoSansCJK-Regular.ttc", "\u6f22\u5b57\u304b\u306a\ud55c\uae00")
PACKAGES = (
    "fonts-cantarell", "fonts-ebgaramond", "fonts-stix", "fonts-hosny-amiri", "fonts-dejavu-core", "fonts-liberation",
    "fonts-lato", "fonts-noto-color-emoji", "fonts-cascadia-code", "fonts-noto-cjk",
    "woff2", "woff-tools", "eot-utils", "opentype-sanitizer", "libharfbuzz-bin",
)


def run(command):
    done = subprocess.run([str(part) for part in command], capture_output=True, stdin=subprocess.DEVNULL, timeout=900)
    if done.returncode != 0:
        raise ValueError(f"{command[0]} exits {done.returncode}: {(done.stderr + done.stdout).decode(errors='replace')[-300:]}")
    return done.stdout


def tables(font):
    reader = font.reader
    found = {tag: bytes(reader[tag]) for tag in reader.keys()}
    if "head" in found:
        found["head"] = found["head"][:8] + bytes(4) + found["head"][12:]
    return found


def total(data):
    padded = data + bytes(-len(data) % 4)
    return sum(int.from_bytes(padded[at : at + 4], "big") for at in range(0, len(padded), 4)) & 0xFFFFFFFF


def checksum_problems(path):
    data = path.read_bytes()
    found = [] if total(data) == 0xB1B0AFBA else ["the whole-file checksum is wrong"]
    for index in range(int.from_bytes(data[4:6], "big")):
        entry = data[12 + 16 * index : 28 + 16 * index]
        stated, offset, length = (int.from_bytes(entry[at : at + 4], "big") for at in (4, 8, 12))
        body = data[offset : offset + length]
        if entry[:4] == b"head":
            body = body[:8] + bytes(4) + body[12:]
        if total(body) != stated:
            found.append(f"the checksum of {entry[:4].decode()} is wrong")
    return found


def table_problems(want, got):
    names = sorted(want.keys() ^ got.keys())
    changed = [tag for tag in want.keys() & got.keys() if want[tag] != got[tag]]
    return ([f"tables only on one side: {names}"] if names else []) + ([f"tables changed: {sorted(changed)}"] if changed else [])


def shape(path, text):
    return run(["hb-shape", "--no-glyph-names", path, text]), run(["hb-view", "--font-size=48", "--output-format=png", path, text])


def warnings(path):
    done = subprocess.run(["ots-sanitize", str(path), "/dev/null"], capture_output=True, stdin=subprocess.DEVNULL, timeout=900)
    return done.returncode, {line.strip() for line in (done.stdout + done.stderr).decode(errors="replace").splitlines() if "successfully" not in line}


def unwrap(path, folder):
    copy = folder / f"unwrapped{path.suffix}"
    copy.write_bytes(path.read_bytes())
    if path.suffix == ".woff2":
        run(["woff2_decompress", copy])
        return copy.with_suffix(".ttf")
    if path.suffix == ".woff":
        out = folder / "unwrapped.sfnt"
        out.write_bytes(run(["woff2sfnt", copy]))
        return out
    return copy


def sources(original, folder):
    base = folder / original.name
    base.write_bytes(original.read_bytes())
    yield base
    run(["sfnt2woff", base])
    yield base.with_suffix(".woff")
    run(["woff2_compress", base])
    yield base.with_suffix(".woff2")
    eot = base.with_suffix(".eot")
    eot.write_bytes(run(["mkeot", base]))
    yield eot


def compare(out, want, text, seen, folder):
    plain = unwrap(out, folder)
    problems = table_problems(want, tables(TTFont(plain, lazy=True)))
    if out.suffix == ".woff":
        problems += table_problems(want, tables(TTFont(out, lazy=True)))
    if out.suffix in (".ttf", ".otf"):
        problems += checksum_problems(out)
    code, said = warnings(out)
    if (code, said) != seen["sanitizer"]:
        problems.append(f"ots-sanitize exits {code} and says {sorted(said - seen['sanitizer'][1])[:3]}")
    if shape(plain, text) != seen["shape"]:
        problems.append("hb-shape or hb-view differ")
    return problems


def convert(binary, source, target, out, *options):
    out.unlink(missing_ok=True)
    run([binary, "convert", source, "--to", target, "-o", out, *options])
    return out


def main():
    parser = argparse.ArgumentParser(description="Check font conversions against independent programs.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    print(f"{datetime.date.today()} fontTools {importlib.metadata.version('fonttools')}")
    print(run(["dpkg-query", "-W", *PACKAGES]).decode().strip())
    checks, problems = 0, []

    def report(label, action):
        nonlocal checks
        checks += 1
        begun = time.monotonic()
        try:
            found = action()
        except (ValueError, KeyError) as error:
            found = [str(error)]
        print(f"{'DIFF' if found else 'PASS':5} {label} ({time.monotonic() - begun:.0f} s)", flush=True)
        problems.extend(f"{label}: {problem}" for problem in found)

    with tempfile.TemporaryDirectory() as temporary:
        base = pathlib.Path(temporary).resolve()
        for name, text in FONTS:
            original = SYSTEM / name
            folder = base / original.stem
            work = folder / "work"
            work.mkdir(parents=True)
            seen = {"sanitizer": warnings(original), "shape": shape(original, text)}
            for source in sources(original, folder):
                want = tables(TTFont(original if source.suffix == ".eot" else unwrap(source, work), lazy=True))
                for target in (original.suffix[1:], "woff", "woff2"):
                    if target == source.suffix[1:]:
                        continue
                    label = f"{source.name} to {target}"
                    report(label, lambda: compare(convert(binary, source, target, work / f"out.{target}"), want, text, seen, work))
        name, text = COLLECTION
        original = SYSTEM / name
        folder = base / "collection"
        folder.mkdir()
        members = TTCollection(original, lazy=True).fonts
        for index, member in enumerate(members):
            def check_member():
                out = convert(binary, original, "otf", folder / "member.otf", "--page", str(index))
                found = table_problems(tables(member), tables(TTFont(out, lazy=True))) + checksum_problems(out)
                code, said = warnings(out)
                found += [f"ots-sanitize exits {code} and says {sorted(said)[:3]}"] if code or said else []
                pair = [run(["hb-shape", "--no-glyph-names", *choice, text]) for choice in ([f"--face-index={index}", original], [out])]
                return found + ([] if pair[0] == pair[1] else ["hb-shape differs"])
            report(f"{original.name} member {index} to otf", check_member)
    print(f"{checks} checks, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
