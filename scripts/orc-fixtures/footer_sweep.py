import argparse
import concurrent.futures
import pathlib
import subprocess
import tempfile

import pyarrow.orc as pyarrow_orc
import pyorc

MUTATIONS = [
    lambda b: 0,
    lambda b: 255,
    lambda b: (b + 1) & 255,
    lambda b: (b - 1) & 255,
    *[lambda b, bit=bit: b ^ (1 << bit) for bit in range(8)],
]


def convert(cli, source, target):
    run = subprocess.run(
        [cli, "convert", str(source), "-o", str(target), "--to", "csv", "--overwrite"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=60,
    )
    return target.read_bytes() if run.returncode == 0 else None


def refused_by_orc_cpp(path):
    try:
        pyarrow_orc.read_table(path)
        with open(path, "rb") as handle:
            list(pyorc.Reader(handle))
    except Exception:
        return True
    return False


def sweep(cli, original, offsets, baseline):
    changed = disagreements = refused = same = 0
    found = []
    with tempfile.TemporaryDirectory() as scratch:
        scratch = pathlib.Path(scratch)
        for offset in offsets:
            for index, mutate in enumerate(MUTATIONS):
                value = mutate(original[offset])
                if value == original[offset]:
                    continue
                damaged = bytearray(original)
                damaged[offset] = value
                path = scratch / "m.orc"
                path.write_bytes(damaged)
                out = convert(cli, path, scratch / "o.csv")
                if out is None:
                    refused += 1
                elif out == baseline:
                    same += 1
                else:
                    changed += 1
                    if refused_by_orc_cpp(path):
                        disagreements += 1
                        found.append((offset, value))
    return changed, disagreements, refused, same, found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--orc", required=True, type=pathlib.Path)
    parser.add_argument("--from-offset", type=int, default=0)
    parser.add_argument("--workers", type=int, default=4)
    args = parser.parse_args()
    original = args.orc.read_bytes()
    with tempfile.TemporaryDirectory() as scratch:
        baseline = convert(args.cli, args.orc, pathlib.Path(scratch) / "base.csv")
    offsets = list(range(args.from_offset, len(original)))
    shards = [offsets[i :: args.workers] for i in range(args.workers)]
    totals = [0, 0, 0, 0]
    found = []
    with concurrent.futures.ProcessPoolExecutor(args.workers) as pool:
        for part in pool.map(
            sweep, [args.cli] * args.workers, [original] * args.workers, shards, [baseline] * args.workers
        ):
            for slot in range(4):
                totals[slot] += part[slot]
            found += part[4]
    print("exit-0 value changes:", totals[0])
    print("of those refused by pyarrow.orc or pyorc:", totals[1])
    print("refused by Iqleb:", totals[2])
    print("exit 0, output unchanged:", totals[3])
    for offset, value in sorted(found):
        print("disagreement at offset", offset, "value", value)


main()
