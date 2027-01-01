import hashlib
import subprocess

from harness import Case

from .common import FFMPEG, FLAC, call, command, common_versions, ffmpeg, filee, generate, iqleb, rustyfiles

SECONDS = 600
CLIP = 60


def ffmpeg_make(*before_output):
    def build(target):
        call(FFMPEG, "-nostdin", "-loglevel", "error", "-y", *before_output, target)

    return build


def probe(path, stream, entry):
    done = subprocess.run(
        ["/usr/local/bin/ffprobe" if FFMPEG == "/usr/local/bin/ffmpeg" else "ffprobe", "-v", "error",
         "-select_streams", stream, "-show_entries", f"stream={entry}", "-of", "csv=p=0", path],
        capture_output=True, text=True, check=True,
    )
    return done.stdout.strip()


def decoded(path, stream, *shape):
    done = subprocess.run(
        [FFMPEG, "-nostdin", "-loglevel", "error", "-i", path, "-map", stream, *shape, "-"],
        capture_output=True, check=True,
    )
    return hashlib.sha256(done.stdout).hexdigest(), len(done.stdout)


PCM = ("-f", "s16le", "-acodec", "pcm_s16le")


def audio(reference, lossless=True):
    def check(path):
        codec = probe(path, "a:0", "codec_name")
        got, length = decoded(path, "0:a:0", *PCM)
        want, expected = decoded(reference, "0:a:0", *PCM)
        if got == want:
            return f"{codec}, samples identical"
        if lossless and codec not in ("aac", "mp3", "vorbis", "opus"):
            raise ValueError(f"{codec} samples differ ({length} bytes, expected {expected})")
        if abs(length - expected) > 0.02 * expected:
            raise ValueError(f"{codec} duration differs ({length} bytes, expected {expected})")
        return f"LOSSY {codec}, not the same work as a lossless output"

    return check


def remux(reference):
    def check(path):
        video = probe(path, "v:0", "codec_name")
        sound = probe(path, "a:0", "codec_name")
        got, _ = decoded(path, "0:v:0", "-f", "framemd5")
        want, _ = decoded(reference, "0:v:0", "-f", "framemd5")
        frames = probe(path, "v:0", "duration")
        same_packets = decoded(path, "0:v:0", "-c", "copy", "-f", "h264", "-bsf:v", "h264_mp4toannexb")[1]
        original = decoded(reference, "0:v:0", "-c", "copy", "-f", "h264", "-bsf:v", "h264_mp4toannexb")[1]
        if video == "h264" and abs(same_packets - original) <= 0.001 * original:
            return f"video stream copied ({video}+{sound})"
        return f"RE-ENCODED to {video}+{sound}, not the same work as a stream copy ({frames}s, frames {'equal' if got == want else 'differ'})"

    return check


def extracted(reference):
    def check(path):
        codec = probe(path, "a:0", "codec_name")
        _, length = decoded(path, "0:a:0", *PCM)
        _, expected = decoded(reference, "0:a:0", *PCM)
        if abs(length - expected) > 0.02 * expected:
            raise ValueError(f"{length} PCM bytes, expected about {expected}")
        return f"{codec}, full duration"

    return check


def sox(suffix, *extra):
    return command(suffix, lambda s, o: ["/usr/bin/sox", s, *extra, o])


def cases(corpus, paths):
    tone = f"sine=frequency=440:sample_rate=44100:duration={SECONDS}"
    noise = f"anoisesrc=sample_rate=44100:amplitude=0.08:duration={SECONDS}:seed=1337"
    wav = generate(corpus / "tone.wav", ffmpeg_make(
        "-f", "lavfi", "-i", tone, "-f", "lavfi", "-i", noise,
        "-filter_complex", "[0:a][1:a]amerge=inputs=2", "-c:a", "pcm_s16le"))
    flac = generate(corpus / "tone.flac", ffmpeg_make("-i", wav, "-c:a", "flac"))
    mp3 = generate(corpus / "tone.mp3", ffmpeg_make("-i", wav, "-c:a", "libmp3lame", "-b:a", "192k"))
    mp4 = generate(corpus / "clip.mp4", ffmpeg_make(
        "-f", "lavfi", "-i", f"testsrc2=size=1280x720:rate=30:duration={CLIP}",
        "-f", "lavfi", "-i", f"sine=frequency=330:sample_rate=48000:duration={CLIP}",
        "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"))
    mkv = generate(corpus / "clip.mkv", ffmpeg_make("-i", mp4, "-c", "copy"))
    minutes = f"{SECONDS // 60} min stereo 16-bit"
    clip = f"{CLIP} s 720p H.264 + AAC"
    copy = ("-map", "0:v:0", "-map", "0:a:0", "-c", "copy")

    return [
        Case("wav_to_flac", "media", f"WAV to FLAC, level 5 ({minutes})", [wav], {
            "iqleb": iqleb(paths, "flac"),
            "flac": command("flac", lambda s, o: [FLAC, "-5", "-s", "-f", "-o", o, s]),
            "ffmpeg": ffmpeg("flac", "-compression_level", "5"),
            "sox": sox("flac", "-C", "5"),
            "filee": filee(paths, "flac"), "rustyfiles": rustyfiles(paths, "flac"),
        }, audio(wav)),
        Case("flac_to_wav", "media", f"FLAC to WAV ({minutes})", [flac], {
            "iqleb": iqleb(paths, "wav"),
            "flac": command("wav", lambda s, o: [FLAC, "-d", "-s", "-f", "-o", o, s]),
            "ffmpeg": ffmpeg("wav"), "sox": sox("wav"),
            "filee": filee(paths, "wav"), "rustyfiles": rustyfiles(paths, "wav"),
        }, audio(wav)),
        Case("wav_to_aiff", "media", f"WAV to AIFF ({minutes})", [wav], {
            "iqleb": iqleb(paths, "aiff"), "ffmpeg": ffmpeg("aiff"), "sox": sox("aiff"),
            "filee": filee(paths, "aiff"),
        }, audio(wav)),
        Case("wav_to_m4a", "media", f"WAV to M4A ({minutes})", [wav], {
            "iqleb": iqleb(paths, "m4a"), "ffmpeg": ffmpeg("m4a", "-c:a", "alac"),
            "filee": filee(paths, "m4a"), "rustyfiles": rustyfiles(paths, "m4a"),
        }, audio(wav, lossless=False), "Iqleb writes lossless ALAC and ffmpeg is set to ALAC. Rows marked LOSSY encode AAC, which is different work."),
        Case("mp3_to_wav", "media", f"MP3 to WAV ({minutes})", [mp3], {
            "iqleb": iqleb(paths, "wav"), "ffmpeg": ffmpeg("wav"),
            "filee": filee(paths, "wav"), "rustyfiles": rustyfiles(paths, "wav"),
        }, extracted(mp3), "MP3 decoders differ in the last bits and in padding, so only duration is checked. Iqleb writes 32-bit float WAV here, twice the size of 16-bit."),
        Case("mp4_to_mkv", "media", f"MP4 to MKV ({clip})", [mp4], {
            "iqleb": iqleb(paths, "mkv"), "ffmpeg": ffmpeg("mkv", *copy),
            "filee": filee(paths, "mkv"),
        }, remux(mp4)),
        Case("mkv_to_mp4", "media", f"MKV to MP4 ({clip})", [mkv], {
            "iqleb": iqleb(paths, "mp4"), "ffmpeg": ffmpeg("mp4", *copy),
            "filee": filee(paths, "mp4"), "rustyfiles": rustyfiles(paths, "mp4"),
        }, remux(mp4)),
        Case("mp4_to_wav", "media", f"Audio from MP4 to WAV ({clip})", [mp4], {
            "iqleb": iqleb(paths, "wav"), "ffmpeg": ffmpeg("wav", "-vn"),
            "filee": filee(paths, "wav"), "rustyfiles": rustyfiles(paths, "wav"),
        }, extracted(mp4), "Iqleb does not decode AAC, so it refuses this conversion by design."),
    ]


def versions(paths):
    return common_versions(paths, ["iqleb", "ffmpeg", "flac", "sox", "filee", "rustyfiles"])
