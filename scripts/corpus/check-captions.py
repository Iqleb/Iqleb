import argparse
import datetime
import hashlib
import pathlib
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

CUES = [
    (1000, 2500, ["Hello <i>world</i>"]),
    (3040, 4000, ["مرحبا ١٢٣", "second line"]),
    (3723456, 3725000, ['A & B, 100% "q"']),
]
ITALIC = ("<i>", "</i>")
LITERAL = str.maketrans("<>", "\x11\x12")
SOURCE = "1\n00:00:01,000 --> 00:00:02,500\nHello <i>world</i>\n\n2\n00:00:03,040 --> 00:00:04,000\nمرحبا ١٢٣\nsecond line\n\n3\n01:02:03,456 --> 01:02:05,000\nA & B, 100% \"q\"\n"
ASS_HEADER = """[Script Info]
ScriptType: v4.00+
PlayResX: 384
PlayResY: 288
WrapStyle: 0
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,2,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
SSA_HEADER = """[Script Info]
ScriptType: v4.00
PlayResX: 384
PlayResY: 288
WrapStyle: 0

[V4 Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding
Style: Default,Arial,20,16777215,255,0,0,0,0,1,2,2,2,10,10,10,0,1

[Events]
Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
TTML = "{http://www.w3.org/ns/ttml}"
STYLE = "{http://www.w3.org/ns/ttml#styling}fontStyle"
NAMES = {"srt": "SRT", "vtt": "WebVTT", "ass": "ASS", "ssa": "SSA", "ttml": "TTML", "sbv": "SBV", "lrc": "LRC", "microdvd": "MicroDVD", "plain-text": "Plain text"}
TARGETS = {
    "srt": [target for target in NAMES if target != "srt"],
    "vtt": [target for target in NAMES if target != "vtt"],
    "ass": ["srt", "vtt", "ssa", "ttml", "sbv", "microdvd", "plain-text"],
    "ttml": ["srt", "vtt", "ass", "ssa", "sbv", "microdvd", "plain-text"],
    "lrc": ["srt", "vtt", "plain-text"],
}
SUFFIX = {"microdvd": "sub", "plain-text": "txt"}
FRAME = 40


def clock(milliseconds, mark="."):
    seconds, rest = divmod(milliseconds, 1000)
    return f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02}{mark}{rest:03}"


def centiseconds(milliseconds):
    return (milliseconds + 5) // 10 * 10


def ass_clock(milliseconds):
    return clock(centiseconds(milliseconds))[1:-1]


def escaped(text):
    return text.replace("&", "&amp;").replace("<i>", "\0").replace("</i>", "\1").replace("<", "&lt;").replace(">", "&gt;").replace("\0", "<i>").replace("\1", "</i>")


def plain(line):
    return line.replace(ITALIC[0], "").replace(ITALIC[1], "")


def frame(milliseconds):
    return (milliseconds + FRAME // 2) // FRAME


def source_cues(kind):
    if kind == "ass":
        return [(centiseconds(start), centiseconds(end), lines) for start, end, lines in CUES]
    if kind == "ttml":
        return [(start, end, [plain(line) for line in lines]) for start, end, lines in CUES]
    if kind == "lrc":
        starts = [centiseconds(start) for start, _, _ in CUES]
        lines = [[line.translate(LITERAL) for line in lines] for _, _, lines in CUES]
        return [
            (starts[0], starts[1], lines[0]),
            (starts[1], starts[2], lines[1][:1]),
            (starts[1], starts[2], lines[1][1:]),
            (starts[2], starts[2] + 5000, lines[2]),
        ]
    return CUES


def literal(text, target="srt"):
    less, more = ("&lt;", "&gt;") if target == "vtt" else ("<", ">")
    return text.replace("\x11", less).replace("\x12", more)


def written(target, cues):
    return literal(rendered(target, cues), target)


def rendered(target, cues):
    if target == "srt":
        return "\n".join(f"{index}\n{clock(start, ',')} --> {clock(end, ',')}\n" + "".join(f"{line}\n" for line in lines) for index, (start, end, lines) in enumerate(cues, 1))
    if target == "vtt":
        return "WEBVTT\n" + "".join(f"\n{clock(start)} --> {clock(end)}\n" + "".join(f"{escaped(line)}\n" for line in lines) for start, end, lines in cues)
    if target in ("ass", "ssa"):
        texts = [r"\N".join(lines).replace("<i>", r"{\i1}").replace("</i>", r"{\i0}") for _, _, lines in cues]
        header, first = (ASS_HEADER, "0") if target == "ass" else (SSA_HEADER, "Marked=0")
        return header + "".join(f"Dialogue: {first},{ass_clock(start)},{ass_clock(end)},Default,,0,0,0,,{text}\n" for (start, end, _), text in zip(cues, texts))
    if target == "sbv":
        return "\n".join(f"{clock(start)[1:]},{clock(end)[1:]}\n" + "".join(f"{plain(line)}\n" for line in lines) for start, end, lines in cues)
    if target == "lrc":
        return "".join(f"[{centiseconds(start) // 60000:02}:{centiseconds(start) % 60000 / 1000:05.2f}]{' '.join(plain(line) for line in lines)}\n" for start, _, lines in cues)
    if target == "microdvd":
        return "{1}{1}25\n" + "".join(f"{{{frame(start)}}}{{{frame(end)}}}" + ("{y:i}" if any(ITALIC[0] in line for line in lines) else "") + "|".join(plain(line) for line in lines) + "\n" for start, end, lines in cues)
    if target == "plain-text":
        return "\n".join("".join(f"{plain(line)}\n" for line in lines) for _, _, lines in cues)
    paragraphs = "".join(
        f'      <p begin="{clock(start)}" end="{clock(end)}">' + "<br/>".join(escaped(line).replace('<i>', '<span tts:fontStyle="italic">').replace("</i>", "</span>") for line in lines) + "</p>\n"
        for start, end, lines in cues
    )
    return f'<?xml version="1.0" encoding="UTF-8"?>\n<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" xml:lang="">\n  <body>\n    <div>\n{paragraphs}    </div>\n  </body>\n</tt>\n'


def notes(source, target, cues):
    name = NAMES[target]
    lost = []
    if target in ("sbv", "lrc", "plain-text") and source in ("srt", "vtt", "ass"):
        lost.append("italic spans (<i>): 1")
    if target == "lrc":
        lost += ["cue end times: 3", "line breaks inside a cue: 1"]
    if source == "ass":
        lost += ["script info and comment lines: 6", "style definitions: 1"]
    if source == "ttml":
        lost.append("regions and region references: 4")
    if source == "lrc":
        lost.append("ID tags such as [ti:] and [ar:]: 2")
    lines = [f"note: {name} has no counterpart for {what} left out; the cue text is kept." for what in lost]
    if target in ("ass", "ssa", "lrc"):
        rounded = sum(1 for start, end, _ in cues if start != centiseconds(start) or (target != "lrc" and end != centiseconds(end)))
        if rounded:
            lines.append(f"note: {name} keeps times to the centisecond: {rounded} cue had a time rounded to the nearest centisecond.")
    if source == "lrc" and target == "srt":
        lines.append("note: SRT cannot mark text such as <b> as plain text: 1 cue will lose such text when the file is read.")
    if source == "lrc" and target != "plain-text":
        lines.append("note: Cues that overlap the cue ahead of them: 1; their times are written as the input gives them.")
        lines.append("note: LRC cues have a start only: each one ends where the next later cue starts, and the last one lasts 5 seconds.")
    return lines


def ffmpeg(*args):
    return subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", *args], capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=120).stdout


def ttml_cues(path):
    cues = []
    for paragraph in ET.parse(path).getroot().iter(f"{TTML}p"):
        text = paragraph.text or ""
        for child in paragraph:
            if child.tag == f"{TTML}br":
                text += "\n"
            elif child.tag == f"{TTML}span" and child.attrib == {STYLE: "italic"}:
                text += f"<i>{child.text}</i>"
            else:
                raise ValueError(f"unexpected TTML element {child.tag}")
            text += child.tail or ""
        cues.append((paragraph.get("begin"), paragraph.get("end"), text.split("\n")))
    return cues


def seen_by_ffmpeg(path):
    cues = []
    for block in ffmpeg("-i", str(path), "-f", "srt", "-").decode().strip().split("\n\n"):
        _, timing, *lines = block.splitlines()
        start, end = timing.split(" --> ")
        cues.append((start, end, [line.replace('<font size="20">', "").replace("</font>", "") for line in lines]))
    return cues


def read_back_problems(target, path, cues):
    if target == "plain-text":
        return []
    if target == "ttml":
        want = [(clock(start), clock(end), lines) for start, end, lines in cues]
        got = ttml_cues(path)
    else:
        if target in ("ass", "ssa"):
            cues = [(centiseconds(start), centiseconds(end), lines) for start, end, lines in cues]
        if target in ("sbv", "lrc"):
            cues = [(start, end, [plain(line) for line in lines]) for start, end, lines in cues]
        if target == "lrc":
            cues = [(centiseconds(start), end, [" ".join(lines)]) for start, end, lines in cues]
        if target == "microdvd":
            cues = [(frame(start) * FRAME, frame(end) * FRAME, [f"<i>{plain(line)}</i>" if ITALIC[0] in line else line for line in lines]) for start, end, lines in cues]
        want = [(clock(start, ","), clock(end, ","), [literal(line) for line in lines]) for start, end, lines in cues]
        got = seen_by_ffmpeg(path)
        if target == "lrc":
            want = [(start, lines) for start, _, lines in want]
            got = [(start, lines) for start, _, lines in got]
    return [] if got == want else [f"the reader sees {got}"]


def digests(folder):
    return {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in folder.iterdir()}


def check(binary, folder, source, target, cues):
    out = folder / f"{source.name}.out.{SUFFIX.get(target, target)}"
    before = digests(folder)
    run = subprocess.run([binary, "convert", str(source), "--to", target, "-o", str(out), *(["--frame-rate", "25"] if target == "microdvd" else [])], capture_output=True, stdin=subprocess.DEVNULL, timeout=120)
    after = digests(folder)
    if run.returncode != 0 or after.pop(out.name, None) is None:
        return [f"exit {run.returncode}: {run.stderr}"]
    problems = []
    if after != before:
        problems.append("another file appeared, vanished or changed")
    if run.stdout != f"{source} → {out} ({len(cues)} cues)\n".encode():
        problems.append(f"stdout {run.stdout!r}")
    want_stderr = notes(source.suffix[1:], target, cues)
    if run.stderr != "".join(f"{line}\n" for line in want_stderr).encode():
        problems.append(f"stderr {run.stderr!r}")
    text = out.read_bytes().decode("utf-8")
    if text != written(target, cues):
        problems.append(f"output {text!r}")
    try:
        problems += read_back_problems(target, out, cues)
    except Exception as error:
        problems.append(f"{type(error).__name__}: {error}")
    return problems


def main():
    parser = argparse.ArgumentParser(description="Check caption conversions against ffmpeg and ElementTree.")
    parser.add_argument("binary")
    args = parser.parse_args()
    binary = str(pathlib.Path(args.binary).resolve())
    checks = 0
    problems = []
    version = subprocess.run(["ffmpeg", "-version"], capture_output=True, text=True, check=True, stdin=subprocess.DEVNULL).stdout.split()[2]
    print(f"{datetime.date.today()} ffmpeg {version}")
    with tempfile.TemporaryDirectory() as temporary:
        folder = pathlib.Path(temporary).resolve()
        original = folder / "source.srt"
        original.write_text(SOURCE, encoding="utf-8")
        for kind, targets in TARGETS.items():
            source = folder / f"ffmpeg.{kind}"
            ffmpeg("-i", str(original), str(source))
            cues = source_cues(kind)
            for target in targets:
                found = check(binary, folder, source, target, cues)
                checks += 1
                label = f"ffmpeg {kind} to {target}"
                print(f"{'DIFF' if found else 'PASS':5} {label}")
                problems += [f"{label}: {problem}" for problem in found]
    print(f"{checks} checks, {len(problems)} problems")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
