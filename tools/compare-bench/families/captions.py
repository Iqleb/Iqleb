import re

from harness import Case

from .common import PYSUBS2, command, common_versions, ffmpeg, filee, generate, iqleb

CUES = 20_000


def clock(milliseconds, mark):
    hours, rest = divmod(milliseconds, 3_600_000)
    minutes, rest = divmod(rest, 60_000)
    seconds, rest = divmod(rest, 1_000)
    return f"{hours:02}:{minutes:02}:{seconds:02}{mark}{rest:03}"


def srt(target):
    with open(target, "w") as handle:
        for index in range(CUES):
            start = index * 1500
            handle.write(f"{index + 1}\n{clock(start, ',')} --> {clock(start + 1200, ',')}\nCUE{index:06} spoken line number {index}\n\n")


def vtt(target):
    with open(target, "w") as handle:
        handle.write("WEBVTT\n\n")
        for index in range(CUES):
            start = index * 1500
            handle.write(f"{clock(start, '.')} --> {clock(start + 1200, '.')}\nCUE{index:06} spoken line number {index}\n\n")


def ass(target):
    def stamp(milliseconds):
        hours, rest = divmod(milliseconds, 3_600_000)
        minutes, rest = divmod(rest, 60_000)
        seconds, rest = divmod(rest, 1_000)
        return f"{hours}:{minutes:02}:{seconds:02}.{rest // 10:02}"

    with open(target, "w") as handle:
        handle.write(
            "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\n"
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
            "Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,2,10,10,10,1\n\n[Events]\n"
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
        )
        for index in range(CUES):
            start = index * 1500
            handle.write(f"Dialogue: 0,{stamp(start)},{stamp(start + 1200)},Default,,0,0,0,,CUE{index:06} spoken line number {index}\n")


def check(path):
    text = path.read_text(encoding="utf-8-sig")
    found = len(set(re.findall(r"CUE\d{6}", text)))
    timed = text.count("-->")
    if found != CUES or timed != CUES:
        raise ValueError(f"{found} cue texts and {timed} timings, expected {CUES}")
    return f"all {CUES} cues and timings"


def tools(paths, target, source_name):
    return {
        "iqleb": iqleb(paths, target),
        "ffmpeg": ffmpeg(target),
        "pysubs2": command(target, lambda s, o: ["/opt/bench/img-venv/bin/python", "-I", "-c",
            "import sys,pysubs2; pysubs2.load(sys.argv[1]).save(sys.argv[2])", s, o]),
        "filee": filee(paths, target),
    }


def cases(corpus, paths):
    subrip = generate(corpus / "talk.srt", srt)
    web = generate(corpus / "talk.vtt", vtt)
    station = generate(corpus / "talk.ass", ass)
    size = f"{CUES:,} cues"
    return [
        Case("srt_to_vtt", "captions", f"SRT to WebVTT ({size})", [subrip], tools(paths, "vtt", "srt"), check),
        Case("vtt_to_srt", "captions", f"WebVTT to SRT ({size})", [web], tools(paths, "srt", "vtt"), check),
        Case("ass_to_srt", "captions", f"ASS to SRT ({size})", [station], tools(paths, "srt", "ass"), check),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "ffmpeg", "pysubs2", "filee"])
