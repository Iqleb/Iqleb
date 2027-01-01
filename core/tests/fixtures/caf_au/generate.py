import struct
from pathlib import Path

OUT = Path(__file__).parent


def sample(frame, channel):
    return (frame * 37 + channel * 1009) % 4001 - 2000


def pcm(frames, channels, kind, big):
    out = bytearray()
    for f in range(frames):
        for c in range(channels):
            v = sample(f, c)
            if kind == "s16":
                out += struct.pack(">h" if big else "<h", v)
            elif kind == "s24":
                raw = (v * 256).to_bytes(4, "big", signed=True)[1:]
                out += raw if big else raw[::-1]
            elif kind == "f32":
                out += struct.pack(">f" if big else "<f", v / 8192.0)
    return bytes(out)


def caf(rate, channels, bits, flags, data, info=None, unknown=False):
    def chunk(kind, body, size=None):
        return kind + struct.pack(">q", len(body) if size is None else size) + body

    desc = struct.pack(">d4sIIIII", rate, b"lpcm", flags, channels * bits // 8, 1, channels, bits)
    out = b"caff" + struct.pack(">HH", 1, 0) + chunk(b"desc", desc)
    if info:
        body = struct.pack(">I", len(info))
        for key, value in info:
            body += key.encode() + b"\0" + value.encode() + b"\0"
        out += chunk(b"info", body)
    body = struct.pack(">I", 0) + data
    return out + chunk(b"data", body, -1 if unknown else None)


def au(code, rate, channels, data, notes=b""):
    notes = notes + b"\0" * (-len(notes) % 4) if notes else b""
    head = b".snd" + struct.pack(">IIIII", 24 + len(notes), len(data), code, rate, channels)
    return head + notes + data


def companded(frames, channels):
    return bytes((f * 7 + c * 61) % 256 for f in range(frames) for c in range(channels))


def boxes(data, start, end):
    at = start
    while at + 8 <= end:
        size, kind = struct.unpack(">I4s", data[at : at + 8])
        yield kind, at + 8, at + size
        at += size


def descend(data, start, end, path):
    for kind, body, stop in boxes(data, start, end):
        if kind == path[0]:
            if len(path) == 1:
                return body, stop
            found = descend(data, body, stop, path[1:])
            if found:
                return found
    return None


def vlq(value):
    out = [value & 0x7F]
    value >>= 7
    while value:
        out.insert(0, (value & 0x7F) | 0x80)
        value >>= 7
    return bytes(out)


def alac_caf(source):
    data = (OUT.parent / "m4a" / source).read_bytes()
    stbl = descend(data, 0, len(data), [b"moov", b"trak", b"mdia", b"minf", b"stbl"])
    stsd = descend(data, *stbl, [b"stsd"])
    entry = stsd[0] + 8
    cookie_at = data.index(b"alac", entry + 36) - 4
    cookie_size = struct.unpack(">I", data[cookie_at : cookie_at + 4])[0]
    cookie = data[cookie_at + 12 : cookie_at + cookie_size]
    frame_length, _, depth, _, _, _, channels = struct.unpack(">IBBBBBB", cookie[:10])[:7]
    rate = struct.unpack(">I", cookie[20:24])[0]
    stsz = descend(data, *stbl, [b"stsz"])
    fixed, count = struct.unpack(">II", data[stsz[0] + 4 : stsz[0] + 12])
    sizes = list(struct.unpack(">%dI" % count, data[stsz[0] + 12 : stsz[0] + 12 + 4 * count]))
    stco = descend(data, *stbl, [b"stco"])
    first = struct.unpack(">I", data[stco[0] + 8 : stco[0] + 12])[0]
    payload = data[first : first + sum(sizes)]
    stts = descend(data, *stbl, [b"stts"])
    entries = struct.unpack(">I", data[stts[0] + 4 : stts[0] + 8])[0]
    valid = sum(
        a * b
        for a, b in (
            struct.unpack(">II", data[stts[0] + 8 + 8 * i : stts[0] + 16 + 8 * i])
            for i in range(entries)
        )
    )
    table = struct.pack(">qqii", count, valid, 0, count * frame_length - valid)
    table += b"".join(vlq(size) for size in sizes)
    desc = struct.pack(">d4sIIIII", rate, b"alac", {16: 1, 24: 3}[depth], 0, frame_length, channels, 0)

    def chunk(kind, body):
        return kind + struct.pack(">q", len(body)) + body

    return (
        b"caff"
        + struct.pack(">HH", 1, 0)
        + chunk(b"desc", desc)
        + chunk(b"kuki", cookie_size.to_bytes(4, "big") + b"alac" + b"\0\0\0\0" + cookie)
        + chunk(b"pakt", table)
        + chunk(b"data", struct.pack(">I", 0) + payload)
    )


files = {
    "mono16-le.caf": caf(
        22050, 1, 16, 2, pcm(800, 1, "s16", False),
        [("title", "Voice memo"), ("artist", "Phone"), ("year", "2021")],
    ),
    "stereo24-be.caf": caf(48000, 2, 24, 0, pcm(600, 2, "s24", True)),
    "float32-le.caf": caf(44100, 2, 32, 3, pcm(500, 2, "f32", False)),
    "unknown-size.caf": caf(16000, 1, 16, 2, pcm(700, 1, "s16", False), unknown=True),
    "mulaw-8k.au": au(1, 8000, 1, companded(1600, 1), b"TITLE=Line one\nCOMMENT=telephony"),
    "alaw-8k.au": au(27, 8000, 2, companded(900, 2)),
    "mono24.au": au(4, 96000, 1, pcm(700, 1, "s24", True)),
    "stereo16.au": au(3, 44100, 2, pcm(800, 2, "s16", True), b"recorded on a bench"),
    "float32.au": au(6, 44100, 2, pcm(500, 2, "f32", True)),
    "alac-stereo16.caf": alac_caf("stereo16.m4a"),
    "alac-mono24.caf": alac_caf("mono24.m4a"),
}
for name, data in files.items():
    (OUT / name).write_bytes(data)


CORPUS = OUT.parent.parent.parent / "fuzz" / "corpus"


def patched(data, at, value):
    return data[:at] + value + data[at + len(value) :]


def seeds(target, prefix, names, extra):
    folder = CORPUS / target
    folder.mkdir(parents=True, exist_ok=True)
    for name in names:
        (folder / f"{prefix}_{Path(name).stem}").write_bytes(files[name])
    for name, data in extra.items():
        (folder / f"{prefix}_{name}").write_bytes(data)


mono = files["mono16-le.caf"]
alac = files["alac-stereo16.caf"]
data_at = mono.index(b"data") + 4
seeds(
    "caf_decode",
    "caf",
    ["mono16-le.caf", "stereo24-be.caf", "float32-le.caf", "unknown-size.caf", "alac-stereo16.caf", "alac-mono24.caf"],
    {
        "truncated_half": mono[: len(mono) // 2],
        "truncated_alac": alac[: len(alac) // 2],
        "flipped_byte": patched(mono, data_at + 20, b"\xff"),
        "lying_data_size": patched(mono, data_at, struct.pack(">q", 1 << 40)),
        "negative_size": patched(mono, data_at, struct.pack(">q", -7)),
        "lying_packet_count": patched(alac, alac.index(b"pakt") + 4 + 8, struct.pack(">q", 1 << 33)),
        "aac_codec": patched(mono, mono.index(b"lpcm"), b"aac "),
        "no_data": mono[: mono.index(b"data")],
    },
)
mulaw = files["mulaw-8k.au"]
seeds(
    "au_decode",
    "au",
    ["mulaw-8k.au", "alaw-8k.au", "mono24.au", "stereo16.au", "float32.au"],
    {
        "truncated_half": mulaw[: len(mulaw) // 2],
        "lying_size": patched(mulaw, 8, struct.pack(">I", 1 << 30)),
        "unknown_size": patched(mulaw, 8, struct.pack(">I", 0xFFFFFFFF)),
        "lying_offset": patched(mulaw, 4, struct.pack(">I", 8)),
        "zero_channels": patched(mulaw, 20, struct.pack(">I", 0)),
        "adpcm_encoding": patched(mulaw, 12, struct.pack(">I", 23)),
        "flipped_byte": patched(mulaw, 40, b"\xff"),
    },
)


def q(value):
    return struct.pack(">q", value)


def free_chunks(count):
    return (b"free" + q(0)) * count


def crc8(data):
    crc = 0
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = ((crc << 1) ^ 0x07) & 0xFF if crc & 0x80 else (crc << 1) & 0xFF
    return crc


def crc16(data):
    crc = 0
    for byte in data:
        crc ^= byte << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x8005) & 0xFFFF if crc & 0x8000 else (crc << 1) & 0xFFFF
    return crc


def flac_caf(total_lie=None, cookie_blocks=None):
    block = 4096
    frames = 2
    streaminfo_fields = lambda total: (
        struct.pack(">HH", block, block)
        + b"\0" * 6
        + ((44100 << 44) | (0 << 41) | (15 << 36) | total).to_bytes(8, "big")
        + b"\0" * 16
    )
    audio = b""
    for number in range(frames):
        head = bytes([0xFF, 0xF8, 0xC9, 0x08, number])
        head += bytes([crc8(head)])
        body = head + b"\x02" + b"".join(struct.pack(">h", sample(number * block + i, 0)) for i in range(block))
        audio += body + struct.pack(">H", crc16(body))
    total = block * frames
    streaminfo = streaminfo_fields(total if total_lie is None else total_lie)
    if cookie_blocks is None:
        cookie = b"fLaC" + bytes([0x80]) + len(streaminfo).to_bytes(3, "big") + streaminfo
    else:
        cookie = b"fLaC" + cookie_blocks
    desc = struct.pack(">d4sIIIII", 44100.0, b"flac", 0, 0, block, 1, 16)

    def chunk(kind, body):
        return kind + q(len(body)) + body

    return (
        b"caff" + struct.pack(">HH", 1, 0)
        + chunk(b"desc", desc)
        + chunk(b"kuki", cookie)
        + chunk(b"pakt", struct.pack(">qqii", 0, total, 0, 0))
        + chunk(b"data", struct.pack(">I", 0) + audio)
    )


desc_at = mono.index(b"desc") + 12
info_at = mono.index(b"info") + 4
kuki_at = alac.index(b"kuki") + 12
pakt_at = alac.index(b"pakt") + 12
unknown = files["unknown-size.caf"]
no_streaminfo = b"fLaC" + bytes([0x84, 0, 0, 8]) + b"\0" * 8
seeds(
    "caf_decode",
    "caf",
    [],
    {
        "converts_flac_mono16": flac_caf(),
        "converts_unknown_size_partial_frame": unknown + b"\x01\x02\x03",
        "converts_chunk_flood": mono[: mono.index(b"data")] + free_chunks(2000) + mono[mono.index(b"data") :],
        "converts_valid_frames_unknown": patched(alac, pakt_at + 8, q(0)),
        "refused_data_size_below_header": patched(mono, data_at, q(3)),
        "refused_chunk_size_minimum": patched(mono, data_at, q(-(1 << 63))),
        "refused_desc_size_beyond": patched(mono, desc_at - 8, q(1 << 40)),
        "refused_info_size_beyond": patched(mono, info_at, q(1 << 33)),
        "refused_kuki_size_beyond": patched(alac, kuki_at - 8, q(1 << 62)),
        "refused_pakt_count_zero": patched(alac, pakt_at, q(0)),
        "refused_pakt_valid_negative": patched(alac, pakt_at + 8, q(-1)),
        "refused_pakt_priming_beyond_total": alac[: pakt_at + 8] + q(0) + struct.pack(">i", 0x7FFFFFFF) + alac[pakt_at + 20 :],
        "refused_pakt_remainder_negative": alac[: pakt_at + 20] + struct.pack(">i", -1) + alac[pakt_at + 24 :],
        "refused_pakt_vlq_overlong": patched(alac, pakt_at + 24, b"\x80\x80\x80\x80\x80\x00"),
        "refused_kuki_frame_length_zero": patched(alac, kuki_at + 12, struct.pack(">I", 0)),
        "refused_kuki_bit_depth_12": patched(alac, kuki_at + 12 + 5, b"\x0c"),
        "refused_kuki_channels_mismatch": patched(alac, kuki_at + 12 + 9, b"\x03"),
        "refused_kuki_rice_limit_zero": patched(alac, kuki_at + 12 + 8, b"\x00"),
        "refused_frames_per_packet_huge": patched(patched(alac, desc_at + 20, struct.pack(">I", 0xFFFFFFFF)), pakt_at + 8, q(0)),
        "refused_rate_fraction": patched(mono, desc_at, struct.pack(">d", 22050.5)),
        "refused_rate_nan": patched(mono, desc_at, struct.pack(">d", float("nan"))),
        "refused_rate_beyond_limit": patched(mono, desc_at, struct.pack(">d", 1e6)),
        "refused_channels_beyond_limit": patched(patched(mono, desc_at + 16, struct.pack(">I", 66)), desc_at + 24, struct.pack(">I", 33)),
        "refused_channels_zero": patched(mono, desc_at + 24, struct.pack(">I", 0)),
        "refused_second_data_lies": mono + b"data" + q(1 << 40) + b"\0" * 8,
        "refused_flac_cookie_without_streaminfo": flac_caf(cookie_blocks=no_streaminfo),
        "refused_flac_total_beyond_audio": flac_caf(total_lie=(1 << 36) - 1),
        "refused_unsupported_version": patched(mono, 4, struct.pack(">H", 2)),
        "refused_ima4_codec": patched(mono, mono.index(b"lpcm"), b"ima4"),
    },
)
seeds(
    "au_decode",
    "au",
    [],
    {
        "converts_unknown_size_partial_frame": patched(files["stereo16.au"], 8, struct.pack(">I", 0xFFFFFFFF)) + b"\x01\x02\x03",
        "converts_size_inside_a_frame": patched(files["stereo16.au"], 8, struct.pack(">I", 800 * 4 - 3)),
        "refused_size_one_below_unknown": patched(mulaw, 8, struct.pack(">I", 0xFFFFFFFE)),
        "refused_size_smaller_than_a_frame": patched(files["stereo16.au"], 8, struct.pack(">I", 3)),
        "refused_offset_at_end": patched(patched(mulaw, 4, struct.pack(">I", len(mulaw))), 8, struct.pack(">I", 0xFFFFFFFF)),
        "refused_offset_past_end": patched(mulaw, 4, struct.pack(">I", len(mulaw) + 1)),
        "refused_offset_inside_header": patched(mulaw, 4, struct.pack(">I", 23)),
        "refused_rate_beyond_limit": patched(mulaw, 16, struct.pack(">I", 768001)),
        "refused_rate_below_limit": patched(mulaw, 16, struct.pack(">I", 999)),
        "refused_channels_beyond_limit": patched(mulaw, 20, struct.pack(">I", 33)),
        "refused_channels_beyond_16_bits": patched(mulaw, 20, struct.pack(">I", 65536)),
        "refused_g721_encoding": patched(mulaw, 12, struct.pack(">I", 23)),
        "refused_g722_encoding": patched(mulaw, 12, struct.pack(">I", 24)),
        "refused_unknown_encoding": patched(mulaw, 12, struct.pack(">I", 99)),
        "refused_encoding_all_ones": patched(mulaw, 12, struct.pack(">I", 0xFFFFFFFF)),
        "refused_empty_data": au(1, 8000, 1, b""),
    },
)


MP3_KBPS = {
    1: [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    2: [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
}
MP3_RATES = [44100, 48000, 32000]
MP3_DECODER_DELAY = 529


def mp3_header(data, at):
    word = int.from_bytes(data[at : at + 4], "big")
    if word >> 21 != 0x7FF:
        return None
    version = {3: 1, 2: 2, 0: 2}.get((word >> 19) & 3)
    layer = (word >> 17) & 3
    bitrate = (word >> 12) & 15
    rate_code = (word >> 10) & 3
    if version is None or layer == 0 or bitrate in (0, 15) or rate_code == 3:
        return None
    rate = MP3_RATES[rate_code] // {3: 1, 2: 2, 0: 4}[(word >> 19) & 3]
    mono = (word >> 6) & 3 == 3
    if layer == 1:
        samples = 1152 if version == 1 else 576
        length = (144000 if version == 1 else 72000) * MP3_KBPS[version][bitrate] // rate + ((word >> 9) & 1)
    else:
        samples = 0
        length = 0
    return {"version": version, "layer": layer, "rate": rate, "mono": mono, "samples": samples, "length": length}


def mp3_frames(data):
    at = 0
    if data[:3] == b"ID3":
        size = 0
        for b in data[6:10]:
            size = size << 7 | (b & 0x7F)
        at = 10 + size
    while at + 4 <= len(data) and mp3_header(data, at) is None:
        at += 1
    first = mp3_header(data, at)
    frames = []
    while at + 4 <= len(data):
        header = mp3_header(data, at)
        if header is None or header["layer"] != 1 or at + header["length"] > len(data):
            break
        frames.append(data[at : at + header["length"]])
        at += header["length"]
    return first, frames


def mp3_tag(frame, header):
    side = (17 if header["mono"] else 32) if header["version"] == 1 else (9 if header["mono"] else 17)
    at = 4 + side
    if frame[at : at + 4] not in (b"Xing", b"Info"):
        return None
    flags = struct.unpack(">I", frame[at + 4 : at + 8])[0]
    at += 8
    count = None
    if flags & 1:
        count = struct.unpack(">I", frame[at : at + 4])[0]
        at += 4
    at += 4 * bool(flags & 2) + 100 * bool(flags & 4) + 4 * bool(flags & 8)
    delay = padding = 0
    if frame[at : at + 4] in (b"LAME", b"Lavf", b"Lavc"):
        packed = frame[at + 21 : at + 24]
        delay = packed[0] << 4 | packed[1] >> 4
        padding = (packed[1] & 0x0F) << 8 | packed[2]
        delay += MP3_DECODER_DELAY
        padding = max(padding - MP3_DECODER_DELAY, 0)
    return count, delay, padding


def mp3_caf(source, tagged=True, valid=None, kind=b".mp3", pakt_extra=b"", sizes=None):
    data = (OUT.parent / "mp3" / source).read_bytes()
    header, frames = mp3_frames(data)
    priming = 0
    total = None
    tag = mp3_tag(frames[0], header) if tagged else None
    if tag:
        frames = frames[1:]
        count, delay, padding = tag
        priming = delay
        if count is not None:
            total = max(count * header["samples"] - delay - padding, 0)
    samples = header["samples"]
    if valid is None:
        valid = total if total is not None else len(frames) * samples
    remainder = max(len(frames) * samples - valid - priming, 0)
    table = struct.pack(">qqii", len(frames), valid, priming, remainder)
    table += b"".join(vlq(len(f)) for f in (frames if sizes is None else sizes)) + pakt_extra
    desc = struct.pack(">d4sIIIII", header["rate"], kind, 0, 0, samples, 1 if header["mono"] else 2, 0)

    def chunk(name, body):
        return name + struct.pack(">q", len(body)) + body

    return (
        b"caff" + struct.pack(">HH", 1, 0)
        + chunk(b"desc", desc)
        + chunk(b"pakt", table)
        + chunk(b"data", struct.pack(">I", 0) + b"".join(frames))
    )


mp3_files = {
    "mp3-stereo.caf": mp3_caf("cbr_stereo.mp3"),
    "mp3-mono22k.caf": mp3_caf("mono_22k.mp3"),
    "mp3-untagged.caf": mp3_caf("no_xing.mp3"),
}
for name, data in mp3_files.items():
    (OUT / name).write_bytes(data)
files.update(mp3_files)

mp3_stereo = mp3_files["mp3-stereo.caf"]
mp3_desc_at = mp3_stereo.index(b"desc") + 12
mp3_pakt_at = mp3_stereo.index(b"pakt") + 12
mp3_sizes_at = mp3_pakt_at + 24
mp3_data_at = mp3_stereo.index(b"data") + 4
first_size = mp3_stereo[mp3_sizes_at : mp3_sizes_at + 2]
seeds(
    "caf_decode",
    "caf",
    ["mp3-stereo.caf", "mp3-mono22k.caf", "mp3-untagged.caf"],
    {
        "truncated_mp3": mp3_stereo[: len(mp3_stereo) // 2],
        "converts_mp3_valid_frames_unknown": patched(mp3_stereo, mp3_pakt_at + 8, q(0)),
        "converts_mp3_priming_hundred": patched(mp3_stereo, mp3_pakt_at + 16, struct.pack(">i", 100)),
        "converts_mp3_frame_length_lies": patched(mp3_stereo, mp3_desc_at + 20, struct.pack(">I", 1)),
        "refused_mp3_without_packet_table": mp3_stereo[: mp3_stereo.index(b"pakt")] + mp3_stereo[mp3_stereo.index(b"data") :],
        "refused_mp3_packet_count_beyond": patched(mp3_stereo, mp3_pakt_at, q(1 << 33)),
        "refused_mp3_packet_count_negative": patched(mp3_stereo, mp3_pakt_at, q(-1)),
        "refused_mp3_valid_negative": patched(mp3_stereo, mp3_pakt_at + 8, q(-1)),
        "refused_mp3_first_packet_too_short": patched(mp3_stereo, mp3_sizes_at, b"\x03"),
        "refused_mp3_first_packet_too_long": patched(mp3_stereo, mp3_sizes_at, b"\x8b\x00"),
        "refused_mp3_packet_size_overlong": patched(mp3_stereo, mp3_sizes_at, b"\x80\x80\x80\x80\x80\x00"),
        "refused_mp3_fixed_packet_size": patched(mp3_stereo, mp3_desc_at + 16, struct.pack(">I", 417)),
        "refused_mp3_rate_mismatch": patched(mp3_stereo, mp3_desc_at, struct.pack(">d", 48000.0)),
        "refused_mp3_channels_mismatch": patched(mp3_stereo, mp3_desc_at + 24, struct.pack(">I", 1)),
        "refused_mp3_payload_header_wiped": patched(mp3_stereo, mp3_data_at + 12, b"\0\0\0\0"),
        "refused_mp3_data_without_frames": patched(mp3_stereo, mp3_data_at, q(4)),
        "refused_mp3_layer2_payload": mp3_caf("layer2.mp3", tagged=False),
    },
)
