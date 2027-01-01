import argparse
import datetime
import json
import pathlib
import subprocess
import sys
import tempfile

import numpy as np

TARGETS = {"wav": "wav", "aiff": "aiff", "flac": "flac", "m4a": "m4a", "caf": "caf", "au": "au"}
INTEGER_ONLY = ("flac", "m4a")
SOX_READS = ("wav", "aiff", "au")
STEP_24 = 2.0**-23
DECODER_STEP = 2e-6
TAGS = {
    "title": "\u0623\u063a\u0646\u064a\u0629 one",
    "artist": "\u00c9mile",
    "album": "Set",
    "album_artist": "Many",
    "track": "3/9",
    "disc": "1/2",
    "date": "2019",
    "genre": "Jazz",
    "comment": "two words",
}
HELD = {
    "wav": ("title", "artist", "album", "track", "date", "genre", "comment"),
    "aiff": ("title", "artist", "comment"),
    "flac": tuple(TAGS),
    "m4a": tuple(TAGS),
    "caf": ("title", "artist", "album", "track", "date", "genre", "comment"),
    "au": ("title", "artist", "album", "genre"),
}
OTHER_NAMES = {"caf": ("track", "disc", "date", "album_artist"), "au": ("track",), "mp3": ("comment",)}
CANONICAL = {"author": "artist", "year": "date", "comments": "comment", "track number": "track"}
VERSIONS = {
    "ffmpeg": ["ffmpeg", "-version"], "flac": ["flac", "--version"], "sox": ["sox", "--version"],
    "oggenc": ["oggenc", "--version"], "lame": ["lame", "--version"],
}


def run(command, data=None):
    feed = {"input": data} if data is not None else {"stdin": subprocess.DEVNULL}
    done = subprocess.run([str(part) for part in command], capture_output=True, timeout=300, **feed)
    if done.returncode != 0:
        raise ValueError(f"{command[0]} exits {done.returncode}: {done.stderr.decode(errors='replace')[-300:]}")
    return done.stdout


def version(command):
    done = subprocess.run(command, capture_output=True, stdin=subprocess.DEVNULL, timeout=60)
    return next(line for line in (done.stdout + done.stderr).decode(errors="replace").splitlines() if any(c.isdigit() for c in line))


def ffmpeg(*options, data=None):
    return run(["ffmpeg", "-v", "error", "-y", *options], data)


def stream(path):
    shown = json.loads(run(["ffprobe", "-v", "error", "-show_streams", "-show_format", "-select_streams", "a:0", "-of", "json", path]))
    found = shown["streams"][0]
    tags = {**shown["format"].get("tags", {}), **found.get("tags", {})}
    held = {CANONICAL.get(name.lower(), name.lower()): value for name, value in tags.items()}
    for name in ("track", "disc"):
        if total := held.get(f"{name}total"):
            held[name] = f"{held[name]}/{total}"
    return int(found["sample_rate"]), found["channels"], held


def samples(path, channels):
    return np.frombuffer(ffmpeg("-i", path, "-map", "0:a:0", "-c:a", "pcm_f64le", "-f", "f64le", "-"), dtype="<f8").reshape(-1, channels)


def sox_samples(path, channels):
    raw = run(["sox", path, "-t", "raw", "-e", "signed", "-b", "32", "-L", "-"])
    return np.frombuffer(raw, dtype="<i4").reshape(-1, channels) / 2.0**31


def signal(rate, channels, frames):
    time = np.arange(frames) / rate
    noise = np.random.default_rng(7)
    tones = [0.4 * np.sin(2 * np.pi * 220 * (index + 1) * time) for index in range(channels)]
    return np.column_stack(tones) + noise.uniform(-0.05, 0.05, (frames, channels))


def sources(folder):
    made = []

    def pcm(channels, rate, frames):
        return signal(rate, channels, frames).astype("<f8").tobytes(), ["-f", "f64le", "-ar", str(rate), "-ac", str(channels), "-i", "-"]

    def add(name, kind, step, build, integer=True):
        path = folder / name
        build(path)
        made.append((path, kind, step, integer))

    tags = [part for name, value in TAGS.items() for part in ("-metadata", f"{name}={value}")]
    shapes = {"stereo": (2, 44_100, 100_003), "mono": (1, 8_000, 20_001), "six": (6, 48_000, 30_000)}
    codecs = {
        "wav": (("pcm_u8", True), ("pcm_s16le", True), ("pcm_s24le", True), ("pcm_s32le", True), ("pcm_f32le", False), ("pcm_f64le", False)),
        "aiff": (("pcm_s16be", True), ("pcm_s24be", True), ("pcm_s32be", True), ("pcm_f32be", False)),
        "caf": (("pcm_s16be", True), ("pcm_s24le", True), ("pcm_f32le", False), ("alac", True)),
        "au": (("pcm_s16be", True), ("pcm_s24be", True), ("pcm_f32be", False), ("pcm_mulaw", True), ("pcm_alaw", True)),
        "flac": (("flac", True),),
        "m4a": (("alac", True),),
    }
    for shape, dimensions in shapes.items():
        data, form = pcm(*dimensions)
        for kind, choices in codecs.items():
            for codec, integer in choices:
                fixed = ["-channel_layout", "5.1"] if dimensions[0] == 6 else []
                add(f"ffmpeg-{codec}-{shape}.{kind}", kind, 0, lambda p: ffmpeg(*form, *tags, *fixed, "-c:a", codec, p, data=data), integer)
    data, form = pcm(*shapes["stereo"])
    for name, kind, codec, sample in (("flac", "flac", "flac", "s16"), ("alac", "m4a", "alac", "s16p"), ("alac", "caf", "alac", "s16p")):
        add(f"ffmpeg-{name}-16.{kind}", kind, 0, lambda p: ffmpeg(*form, *tags, "-c:a", codec, "-sample_fmt", sample, p, data=data))
    loud = (3 * signal(44_100, 2, 50_000)).astype("<f8").tobytes()
    for codec, integer in (("pcm_s16le", True), ("pcm_s24le", True), ("pcm_f32le", False)):
        add(f"ffmpeg-{codec}-loud.wav", "wav", 0, lambda p: ffmpeg(*form, "-c:a", codec, p, data=loud), integer)
    base = folder / "ffmpeg-pcm_s24le-stereo.wav"
    for kind in ("wav", "aiff", "au", "flac"):
        add(f"sox-24.{kind}", kind, 0, lambda p: run(["sox", base, "-b", "24", p]))
    add("flac-tool-24.flac", "flac", 0, lambda p: run(["flac", "-s", "-8", "-o", p, base]))
    small = folder / "ffmpeg-pcm_s16le-stereo.wav"
    add("flac-tool-16.flac", "flac", 0, lambda p: run(["flac", "-s", "-8", "-o", p, small]))
    add("oggenc.ogg", "ogg", DECODER_STEP, lambda p: run(["oggenc", "-Q", "-q", "6", "-o", p, small]), False)
    add("ffmpeg-vorbis.ogg", "ogg", DECODER_STEP, lambda p: ffmpeg("-i", small, "-c:a", "libvorbis", p), False)
    add("lame-cbr.mp3", "mp3", DECODER_STEP, lambda p: run(["lame", "--quiet", "-b", "192", small, p]), False)
    add("lame-vbr.mp3", "mp3", DECODER_STEP, lambda p: run(["lame", "--quiet", "-V", "2", small, p]), False)
    add("ffmpeg-lame.mp3", "mp3", DECODER_STEP, lambda p: ffmpeg("-i", small, "-c:a", "libmp3lame", "-b:a", "128k", p), False)
    return made


def compare(name, want, got, tolerance):
    if got.shape != want.shape:
        return [f"{name}: {got.shape} instead of {want.shape}"]
    worst = float(np.max(np.abs(got - want)))
    return [f"{name}: samples differ by up to {worst:g}"] if worst > tolerance else []


def check(binary, source, kind, target, step, integer, folder):
    out = folder / f"out.{target}"
    out.unlink(missing_ok=True)
    done = subprocess.run([binary, "convert", str(source), "--to", target, "-o", str(out)], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=300)
    if done.returncode != 0:
        return [f"exit {done.returncode}: {done.stderr.strip()}"]
    rate, channels, tags = stream(source)
    out_rate, out_channels, out_tags = stream(out)
    if (rate, channels) != (out_rate, out_channels):
        return [f"{out_rate} Hz, {out_channels} channels instead of {rate} Hz, {channels} channels"]
    want = samples(source, channels)
    tolerance = step + (STEP_24 if target in INTEGER_ONLY and not integer else 0)
    if target in INTEGER_ONLY and not integer:
        want = np.clip(want, -1, 1)
    found = compare("ffmpeg", want, samples(out, channels), tolerance)
    if target in SOX_READS and integer:
        found += compare("sox", want, sox_samples(out, channels), tolerance)
    if target == "flac":
        found += compare("flac", want, samples_of_flac(out, channels, folder), tolerance)
    for name in HELD[target]:
        if name in tags and name not in OTHER_NAMES.get(kind, ()) and out_tags.get(name) != tags[name]:
            found.append(f"tag {name}: {out_tags.get(name)!r} instead of {tags[name]!r}")
    return found


def samples_of_flac(path, channels, folder):
    run(["flac", "-s", "-t", path])
    wav = folder / "decoded.wav"
    run(["flac", "-s", "-d", "-f", "-o", wav, path])
    return samples(wav, channels)


def main():
    parser = argparse.ArgumentParser(description="Check audio conversions against independent programs.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    print(f"{datetime.date.today()} numpy {np.__version__}")
    for name, command in VERSIONS.items():
        print(f"{name}: {version(command)}")
    checks, problems = 0, []
    with tempfile.TemporaryDirectory() as temporary:
        base = pathlib.Path(temporary).resolve()
        made, work = base / "made", base / "work"
        made.mkdir()
        work.mkdir()
        for source, kind, step, integer in sources(made):
            for target in TARGETS:
                if target == kind:
                    continue
                label = f"{source.name} to {target}"
                try:
                    found = check(binary, source, kind, target, step, integer, work)
                except ValueError as error:
                    found = [str(error)]
                checks += 1
                print(f"{'DIFF' if found else 'PASS':5} {label}")
                problems += [f"{label}: {problem}" for problem in found]
    print(f"{checks} checks, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
