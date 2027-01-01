import argparse
import datetime
import json
import pathlib
import subprocess
import sys
import tempfile

import numpy as np

TARGETS = ("mp4", "mov", "mkv", "webm", "3gp", "3g2", "m4v")
OPEN_EDIT_LOST = ("mov", "3gp", "3g2", "m4v")
MATROSKA = ("mkv", "webm")
VIDEO = {
    "h264": ["-c:v", "libx264", "-bf", "2", "-g", "12", "-preset", "fast"],
    "hevc": ["-c:v", "libx265", "-x265-params", "log-level=none:bframes=2", "-g", "12", "-preset", "fast"],
    "mpeg2video": ["-c:v", "mpeg2video", "-bf", "2", "-g", "12", "-q:v", "4"],
    "mpeg4": ["-c:v", "mpeg4", "-g", "12", "-q:v", "4"],
    "h263": ["-c:v", "h263", "-s", "176x144", "-g", "12", "-q:v", "4"],
    "vp8": ["-c:v", "libvpx", "-g", "12", "-deadline", "realtime"],
    "vp9": ["-c:v", "libvpx-vp9", "-g", "12", "-deadline", "realtime", "-cpu-used", "8"],
    "av1": ["-c:v", "libaom-av1", "-g", "12", "-cpu-used", "8", "-usage", "realtime"],
}
AUDIO = {
    "aac": ["-c:a", "aac"],
    "mp3": ["-c:a", "libmp3lame"],
    "opus": ["-c:a", "libopus", "-ar", "48000"],
    "vorbis": ["-c:a", "libvorbis"],
    "flac": ["-c:a", "flac"],
    "alac": ["-c:a", "alac"],
    "mp2": ["-c:a", "mp2"],
    "ac3": ["-c:a", "ac3"],
    "eac3": ["-c:a", "eac3"],
}
PHONE = {"h264", "mpeg4", "h263", "aac"}
MP4 = {"h264", "hevc", "mpeg2video", "mpeg4", "h263", "vp9", "av1", "aac", "mp3", "opus", "flac", "alac", "mp2", "ac3", "eac3"}
CARRIED = {
    "mp4": MP4,
    "m4v": MP4,
    "mov": {"h264", "hevc", "mpeg4", "h263", "aac", "mp3", "alac"},
    "mkv": set(VIDEO) - {"h263"} | set(AUDIO),
    "webm": {"vp8", "vp9", "av1", "opus", "vorbis"},
    "3gp": PHONE,
    "3g2": PHONE,
}
SOURCES = (
    ("mp4", "h264", "aac"), ("mp4", "hevc", "ac3"), ("mp4", "mpeg2video", "mp3"), ("mp4", "mpeg4", "alac"),
    ("mp4", "vp9", "opus"), ("mp4", "av1", "flac"), ("mp4", "h264", "eac3"),
    ("mov", "h264", "aac"), ("mov", "hevc", "alac"), ("mov", "mpeg4", "mp3"),
    ("mkv", "h264", "aac"), ("mkv", "hevc", "flac"), ("mkv", "mpeg2video", "mp2"), ("mkv", "mpeg4", "ac3"),
    ("mkv", "vp8", "vorbis"), ("mkv", "vp9", "opus"), ("mkv", "av1", "eac3"), ("mkv", "h264", "alac"), ("mkv", "h264", "mp3"),
    ("webm", "vp8", "vorbis"), ("webm", "vp9", "opus"), ("webm", "av1", "opus"),
    ("3gp", "h263", "aac"), ("3gp", "h264", "aac"), ("3g2", "mpeg4", "aac"),
    ("m4v", "h264", "aac"),
    ("ts", "h264", "aac"), ("ts", "hevc", "ac3"), ("ts", "mpeg2video", "mp2"), ("ts", "h264", "mp3"),
    ("mpg", "mpeg2video", "mp2"), ("mpg", "mpeg2video", "ac3"),
)
COLOUR = ["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]
CHAPTERS = ";FFMETADATA1\ntitle=\u0641\u064a\u062f\u064a\u0648 one\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=700\ntitle=First\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=700\nEND=2000\ntitle=\u00c9nd\n"
COMPARED = ("codec_name", "width", "height", "pix_fmt", "color_range", "color_space", "color_primaries", "color_transfer", "sample_rate", "channels")
DECODED = {"flac": 0, "alac": 0, "mp3": 2e-6, "vorbis": 2e-6}
FRAME_MP3 = 1152
MORE_SOUND = 1152
STEP = 0.0011
RATE = 48_000
STEREO_16_BIT = 4
VERSIONS = {"ffmpeg": ["ffmpeg", "-version"], "mkvmerge": ["mkvmerge", "--version"], "MP4Box": ["MP4Box", "-version"]}


def run(command, accepted=(0,)):
    done = subprocess.run([str(part) for part in command], capture_output=True, stdin=subprocess.DEVNULL, timeout=300)
    if done.returncode not in accepted:
        raise ValueError(f"{command[0]} exits {done.returncode}: {done.stderr.decode(errors='replace')[-300:]}")
    return done


def version(command):
    done = subprocess.run(command, capture_output=True, stdin=subprocess.DEVNULL, timeout=60)
    return next(line for line in (done.stdout + done.stderr).decode(errors="replace").splitlines() if "ersion" in line or line.startswith("mkvmerge"))


def ffmpeg(*options):
    done = run(["ffmpeg", "-v", "error", "-y", *options])
    return done.stdout, done.stderr.decode(errors="replace").strip()


def frames(path, kind, decoder=()):
    listed, said = ffmpeg("-copyts", "-noautorotate", *decoder, "-i", path, "-map", f"0:{kind}:0", "-fps_mode", "passthrough", "-enc_time_base", "-1", "-f", "framemd5", "-")
    lines = listed.decode().splitlines()
    base = next(line.split(":")[1] for line in lines if line.startswith("#tb"))
    up, down = (int(part) for part in base.split("/"))
    rows = [[part.strip() for part in line.split(",")] for line in lines if not line.startswith("#")]
    return [int(row[2]) * up / down for row in rows], [row[5] for row in rows], said, [int(row[4]) for row in rows]


def sound(path, audio, start):
    decoder = ("-c:a", "mp2float") if audio == "mp2" else ()
    times, _, said, sizes = frames(path, "a", decoder)
    played = np.cumsum([0, *sizes[:-1]]) / STEREO_16_BIT / RATE
    drift = float(np.max(np.abs(np.array(times) - times[0] - played)))
    raw = ffmpeg("-copyts", *decoder, "-i", path, "-map", "0:a:0", "-c:a", "pcm_f32le", "-f", "f32le", "-")[0]
    return np.frombuffer(raw, dtype="<f4").reshape(-1, 2), round((times[0] - start) * RATE), drift, said


def sound_problems(source, out):
    (old, old_at, old_drift, old_said), (new, new_at, new_drift, new_said) = source, out
    tolerance = round(STEP * RATE) + 1
    begin = max(old_at, new_at, 0) + tolerance
    finish = min(old_at + len(old), new_at + len(new)) - tolerance
    late = max(old_at + len(old) - (new_at + len(new)), new_at - max(old_at, 0))
    found = [f"{late} samples of sound are missing at an end"] if late > tolerance else []
    more = max(old_at - new_at, new_at + len(new) - (old_at + len(old)))
    if more > MORE_SOUND:
        found.append(f"{more} samples more sound at an end")
    if new_drift > old_drift + STEP:
        found.append(f"sound is up to {new_drift:.4f} s away from where its samples put it")
    if new_said and not old_said:
        found.append(f"ffmpeg says: {new_said[:200]}")
    want = old[begin - old_at : finish - old_at]
    shifts = sorted(range(-tolerance, tolerance + 1), key=abs)
    if not any(np.array_equal(want, new[begin - new_at + by : finish - new_at + by]) for by in shifts):
        nearest = min(float(np.max(np.abs(want - new[begin - new_at + by : finish - new_at + by]))) for by in shifts)
        found.append(f"sound differs by {nearest:g} at the best fit")
    return found


def probe(path):
    return json.loads(run(["ffprobe", "-v", "error", "-show_streams", "-show_format", "-show_chapters", "-of", "json", path]).stdout)


def track(shown, kind):
    return next(stream for stream in shown["streams"] if stream["codec_type"] == kind)


def rotation(stream):
    return next((side["rotation"] for side in stream.get("side_data_list", []) if "rotation" in side), 0)


def language(stream):
    return stream.get("tags", {}).get("language", "und")


def build(folder):
    made = []
    meta = folder / "meta.txt"
    meta.write_text(CHAPTERS, encoding="utf-8")

    def add(name, kind, video, audio, before=(), after=()):
        path = folder / f"{name}.{kind}"
        inputs = ["-f", "lavfi", "-i", "testsrc2=size=352x288:rate=25:duration=2", "-f", "lavfi", "-i", "aevalsrc=0.3*sin(440*2*PI*t)|0.2*sin(660*2*PI*t*t):s=48000:d=2"]
        tags = ["-metadata:s:a:0", "language=ara", "-map_metadata", "2", "-map_chapters", "2"]
        ffmpeg(*inputs, "-i", meta, "-map", "0:v", "-map", "1:a", *tags, *before, "-pix_fmt", "yuv420p", *VIDEO[video], *COLOUR, *AUDIO[audio], *after, path)
        made.append((path, kind, video, audio))

    for kind, video, audio in SOURCES:
        add(f"ffmpeg-{video}-{audio}", kind, video, audio)
    add("fragmented", "mp4", "h264", "aac", after=["-movflags", "frag_keyframe+delay_moov+default_base_moof"])
    add("variable-rate", "mp4", "h264", "aac", before=["-vf", "select='not(eq(mod(n,5),2))'", "-fps_mode", "vfr"])
    add("variable-rate", "mkv", "h264", "aac", before=["-vf", "select='not(eq(mod(n,5),2))'", "-fps_mode", "vfr"])
    plain = folder / "ffmpeg-h264-aac.mp4"
    turned = folder / "rotated.mp4"
    ffmpeg("-display_rotation:v:0", "90", "-i", plain, "-map", "0", "-c", "copy", turned)
    made.append((turned, "mp4", "h264", "aac"))
    for name, video, audio in (("ffmpeg-h264-aac.mp4", "h264", "aac"), ("ffmpeg-hevc-ac3.mp4", "hevc", "ac3"), ("ffmpeg-mpeg2video-mp3.mp4", "mpeg2video", "mp3"), ("ffmpeg-h264-aac.ts", "h264", "aac"), ("ffmpeg-hevc-flac.mkv", "hevc", "flac")):
        path = folder / f"mkvmerge-{pathlib.Path(name).stem}-{name.rsplit('.')[-1]}.mkv"
        run(["mkvmerge", "-q", "-o", path, folder / name], accepted=(0, 1))
        made.append((path, "mkv", video, audio))
    for name, video, audio in (("ffmpeg-h264-aac.mkv", "h264", "aac"), ("ffmpeg-hevc-ac3.ts", "hevc", "ac3"), ("ffmpeg-vp9-opus.mp4", "vp9", "opus")):
        path = folder / f"mp4box-{pathlib.Path(name).stem}-{name.rsplit('.')[-1]}.mp4"
        run(["MP4Box", "-quiet", "-add", folder / name, "-new", path])
        made.append((path, "mp4", video, audio))
    return made


def outside(source, path, target):
    if target in MATROSKA:
        shown = json.loads(run(["mkvmerge", "-J", path]).stdout)
        kinds = sorted(item["type"] for item in shown["tracks"])
        found = [f"mkvmerge: {item}" for item in shown["warnings"] + shown["errors"]]
        return found + ([] if kinds == ["audio", "video"] else [f"mkvmerge lists {kinds}"])
    done = run(["MP4Box", "-info", path])
    said = (done.stdout + done.stderr).decode(errors="replace")
    count = said.count("# Track ")
    known = (target == "mov" and "type 00000000", source.name == "mkvmerge-ffmpeg-h264-aac-ts.mkv" and "Missing REXT profile", "-mpeg2video-" in source.name and "Cannot find M4V config")
    noted = [line for line in said.splitlines() if ("\x1b[31m" in line or "\x1b[33m" in line) and not any(part and part in line for part in known)]
    return [f"MP4Box: {line.strip()}" for line in noted] + ([] if count == 2 else [f"MP4Box lists {count} tracks"])


def compare(source, out, kind, target, audio):
    before, after = probe(source), probe(out)
    found = []
    if sorted(stream["codec_type"] for stream in after["streams"] if stream["codec_type"] in ("video", "audio")) != ["audio", "video"]:
        return ["not one video and one audio stream"]
    for medium in ("video", "audio"):
        old, new = track(before, medium), track(after, medium)
        for name in COMPARED:
            told = old.get(name, "unknown")
            unnamed = name == "color_range" and target == "mov" or name == "codec_name" and audio == "mp2" and target in ("mp4", "m4v")
            if told != "unknown" and new.get(name) != told and not unnamed:
                found.append(f"{name}: {new.get(name)} instead of {told}")
        if kind != "mov" and language(old) != language(new):
            found.append(f"{medium} language: {language(new)} instead of {language(old)}")
    if rotation(track(before, "video")) != rotation(track(after, "video")):
        found.append(f"rotation: {rotation(track(after, 'video'))} instead of {rotation(track(before, 'video'))}")
    title = before["format"].get("tags", {}).get("title")
    if title and after["format"].get("tags", {}).get("title") != title:
        found.append(f"title: {after['format'].get('tags', {}).get('title')} instead of {title}")
    marks = [[(round(float(item["start_time"]), 2), item["tags"]["title"]) for item in shown["chapters"]] for shown in (before, after)]
    if marks[0] != marks[1] and not source.name.startswith("mp4box"):
        found.append(f"chapters: {marks[1]} instead of {marks[0]}")
    old_times, old_hashes, old_said, _ = frames(source, "v")
    new_times, new_hashes, new_said, _ = frames(out, "v")
    if new_said and not old_said:
        found.append(f"ffmpeg says: {new_said[:200]}")
    if not new_times:
        return found + ["no picture is shown"]
    if old_hashes != new_hashes:
        found.append(f"pictures: {len(new_hashes)} instead of {len(old_hashes)}, {sum(a != b for a, b in zip(old_hashes, new_hashes))} differ")
    else:
        drift = max(abs((new - new_times[0]) - (old - old_times[0])) for old, new in zip(old_times, new_times))
        if drift > STEP:
            found.append(f"picture times differ by up to {drift:.4f} s")
    found += sound_problems(sound(source, audio, old_times[0]), sound(out, audio, new_times[0]))
    return found + outside(source, out, target)


def main():
    parser = argparse.ArgumentParser(description="Check video conversions against independent programs.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    print(datetime.date.today())
    for name, command in VERSIONS.items():
        print(f"{name}: {version(command)}")
    checks, refusals, problems = 0, 0, []

    def report(label, found):
        print(f"{'DIFF' if found else 'PASS':5} {label}")
        problems.extend(f"{label}: {problem}" for problem in found)

    with tempfile.TemporaryDirectory() as temporary:
        base = pathlib.Path(temporary).resolve()
        made, work = base / "made", base / "work"
        made.mkdir()
        work.mkdir()
        for source, kind, video, audio in build(made):
            for target in TARGETS:
                if target == kind or source.name == "fragmented.mp4" and target in OPEN_EDIT_LOST:
                    continue
                label = f"{source.name} to {target}"
                out = work / f"out.{target}"
                out.unlink(missing_ok=True)
                done = subprocess.run([binary, "convert", str(source), "--to", target, "-o", str(out)], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=300)
                checks += 1
                try:
                    if {video, audio} <= CARRIED[target]:
                        found = [f"exit {done.returncode}: {done.stderr.strip()[-300:]}"] if done.returncode else compare(source, out, kind, target, audio)
                    else:
                        refusals += 1
                        found = [] if done.returncode and not out.exists() and ("cannot carry" in done.stderr or "no converter between" in done.stderr) else [f"not refused by codec: {done.stderr.strip()[-200:]}"]
                except ValueError as error:
                    found = [str(error)]
                report(label, found)
            if audio in DECODED and (kind, audio) != ("mkv", "alac"):
                label = f"{source.name} to wav"
                out = work / "out.wav"
                out.unlink(missing_ok=True)
                checks += 1
                try:
                    run([binary, "convert", source, "--to", "wav", "-o", out])
                    heard, written = track(probe(source), "audio"), track(probe(out), "audio")
                    shape = [f"{name}: {written[name]} instead of {heard[name]}" for name in ("sample_rate", "channels") if written[name] != heard[name]]
                    want, got = sound(source, audio, 0)[0], sound(out, audio, 0)[0]
                    extra = len(got) - len(want)
                    if shape:
                        found = shape
                    elif extra < 0 or extra > (FRAME_MP3 if audio == "mp3" else 0):
                        found = [f"{len(got)} samples instead of {len(want)}"]
                    else:
                        worst = min(float(np.max(np.abs(want - got[begin : begin + len(want)]))) for begin in {0, extra})
                        found = [f"samples differ by up to {worst:g}"] if worst > DECODED[audio] else []
                except ValueError as error:
                    found = [str(error)]
                report(label, found)
    print(f"{checks} checks, {refusals} of them refusals, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
