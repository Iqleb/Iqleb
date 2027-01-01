pub use super::error_fields::tag_text as tag;
use super::unqueued;
use iqleb_core::{ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat};
use std::ops::Range;
use std::path::Path;

pub const ENDS_EARLY: &str =
    "the file ends early, so it looks incomplete; download or copy it again";

pub fn refusals(path: &Path) -> Vec<IqlebError> {
    let converted = unqueued::convert(
        path,
        &path.with_extension("out.csv"),
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    );
    let inspected = iqleb_core::inspect(path, None);
    assert_eq!(converted.is_ok(), inspected.is_ok(), "{}", path.display());
    [converted.err(), inspected.err()]
        .into_iter()
        .flatten()
        .collect()
}

pub fn assert_ends_early(path: &Path, context: &str) {
    let errors = refusals(path);
    assert_eq!(errors.len(), 2, "{context}");
    for error in errors {
        assert_eq!(error.kind(), "invalid-data", "{context}: {error}");
        assert_eq!(tag(&error), "file-ends-early", "{context}: {error}");
        assert!(
            error.to_string().ends_with(ENDS_EARLY),
            "{context}: {error}"
        );
    }
}

struct CutRule {
    extensions: &'static [&'static str],
    keeps_silent: fn(whole: &[u8], cut: usize) -> bool,
    reason: &'static str,
}

const SAYS_CONTENT_IS_MISSING: [NoteKind; 3] = [
    NoteKind::AudioEndMissing,
    NoteKind::AudioFramesSkipped,
    NoteKind::VideoStreamDamage,
];
const SAYS_MAIL_IS_MISSING: [&str; 2] = ["mail-ends-early", "mail-message-unreadable"];

const RULES: &[CutRule] = &[
    CutRule {
        extensions: &[
            "fb2", "geojson", "gpx", "ics", "ipynb", "json", "jsonl", "kml", "pdf", "ply", "rtf",
            "stl", "svg", "ttml", "vcf", "xml",
        ],
        keeps_silent: |whole, cut| whole[cut..].iter().all(u8::is_ascii_whitespace),
        reason: "only white space after the last mark is lost",
    },
    CutRule {
        extensions: &["iso", "otf", "tar", "ttf", "xls"],
        keeps_silent: |whole, cut| whole[cut..].iter().all(|byte| *byte == 0),
        reason: "only zero padding is lost",
    },
    CutRule {
        extensions: &[
            "adoc",
            "ass",
            "fwf",
            "html",
            "html-tables",
            "lrc",
            "md",
            "obj",
            "rst",
            "sbv",
            "srt",
            "ssa",
            "sub",
            "vtt",
        ],
        keeps_silent: |_, _| true,
        reason: "no end mark is required: every beginning is a file of its own",
    },
    CutRule {
        extensions: &["stl"],
        keeps_silent: |whole, cut| {
            let mark = b"endsolid";
            position_from_end(whole, mark).is_some_and(|at| cut >= at + mark.len())
        },
        reason: "only the optional name after endsolid is lost",
    },
    CutRule {
        extensions: &["xpt"],
        keeps_silent: |whole, cut| {
            let observations = position(whole, b"HEADER RECORD*******OBS").unwrap() + 80;
            cut >= observations && cut % 80 == 0
        },
        reason: "no row count and no end mark: the rows may end after any 80 byte record",
    },
    CutRule {
        extensions: &["csv", "psv", "tsv", "txt"],
        keeps_silent: |whole, cut| {
            whole[..cut].iter().filter(|byte| **byte == b'"').count() % 2 == 0
        },
        reason: "no end mark: every beginning outside a quoted value is a file of its own",
    },
    CutRule {
        extensions: &["avro", "bson", "jsonl"],
        keeps_silent: |whole, cut| record_ends(whole).contains(&cut),
        reason: "records follow each other with no count and no end mark",
    },
    CutRule {
        extensions: &["eml", "mbox"],
        keeps_silent: |whole, cut| {
            let last = position_from_end(&whole[..cut], b"\nFrom ").unwrap_or(0);
            outer_multipart_is_closed(&whole[last..cut])
        },
        reason: "only a multipart message has an end mark",
    },
    CutRule {
        extensions: &["mp3"],
        keeps_silent: |whole, cut| whole[cut..].starts_with(&whole[..2]),
        reason: "frames have no count and no end mark",
    },
    CutRule {
        extensions: &["mp4"],
        keeps_silent: |whole, cut| {
            let boxes = elements(whole, |rest| big_endian(&rest[..4]));
            let is_media =
                |range: &Range<usize>| &whole[range.start + 4..range.start + 8] == b"mdat";
            let ends: Vec<_> = boxes
                .into_iter()
                .filter(is_media)
                .map(|range| range.end)
                .collect();
            let last_read = ends.iter().rfind(|end| **end <= cut);
            position(whole, b"moof").is_some()
                && last_read.is_some_and(|end| {
                    Some(end) == ends.last() || whole[*end..cut].iter().all(|byte| *byte == 0)
                })
        },
        reason: "fragments have no count, zeros are padding and only an index follows the last one",
    },
    CutRule {
        extensions: &["mkv", "webm"],
        keeps_silent: |whole, cut| {
            let first_cluster = position(whole, CLUSTER).unwrap();
            declares_no_length(whole) && cut > first_cluster && matroska_ends(whole).contains(&cut)
        },
        reason: "a live recording declares no length and ends after any cluster",
    },
    CutRule {
        extensions: &["ts"],
        keeps_silent: |_, cut| cut % 188 == 0,
        reason: "packets have no count and no end mark",
    },
    CutRule {
        extensions: &["m2ts"],
        keeps_silent: |_, cut| cut % 192 == 0,
        reason: "packets have no count and no end mark",
    },
    CutRule {
        extensions: &["mpg", "vob"],
        keeps_silent: |whole, cut| {
            ends_an_element(whole, cut, |rest| match rest[3] {
                0xBA if rest[4] >> 6 == 1 => 14 + usize::from(rest[13] & 7),
                0xBA => 12,
                0xB9 => 4,
                _ => 6 + big_endian(&rest[4..6]),
            })
        },
        reason: "the end code of a program stream is optional",
    },
    CutRule {
        extensions: &["otc", "ttc"],
        keeps_silent: |whole, cut| cut >= first_font_end(whole),
        reason: "the first font, the one that is converted, is whole",
    },
    CutRule {
        extensions: &["tga"],
        keeps_silent: |whole, cut| {
            whole.ends_with(b"TRUEVISION-XFILE.\0") && whole.len() - cut <= 26
        },
        reason: "only the optional footer is lost and every pixel is there",
    },
    CutRule {
        extensions: &["dbf"],
        keeps_silent: |whole, cut| whole[cut..] == [0x1A],
        reason: "only the end mark is lost and the header counts the rows",
    },
    CutRule {
        extensions: &["gif", "png", "qoi"],
        keeps_silent: |whole, cut| {
            let end_mark = match whole[0] {
                0x89 => 12,
                b'G' => 1,
                _ => 8,
            };
            whole.len() - cut <= end_mark
        },
        reason: "only the end mark is lost and every pixel is there",
    },
];

const SEGMENT: &[u8] = b"\x18\x53\x80\x67";
const CLUSTER: &[u8] = b"\x1F\x43\xB6\x75";

fn outer_multipart_is_closed(message: &[u8]) -> bool {
    let Some(at) = position(message, b"boundary=") else {
        return true;
    };
    let value = &message[at + 9..];
    let value = value.strip_prefix(b"\"").unwrap_or(value);
    let length = value
        .iter()
        .take_while(|byte| !b"\";\r\n".contains(byte))
        .count();
    let closing_line = [b"\n--", &value[..length], b"--"].concat();
    position(message, &closing_line).is_some()
}

fn position(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .position(|window| window == wanted)
}

fn position_from_end(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .rposition(|window| window == wanted)
}

fn big_endian(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | usize::from(*byte))
}

fn first_font_end(whole: &[u8]) -> usize {
    let start = big_endian(&whole[12..16]);
    let tables = big_endian(&whole[start + 4..start + 6]);
    whole[start + 12..]
        .chunks(16)
        .take(tables)
        .map(|table| big_endian(&table[8..12]) + big_endian(&table[12..16]))
        .max()
        .unwrap()
}

fn elements(whole: &[u8], length: impl Fn(&[u8]) -> usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < whole.len() {
        let end = at + length(&whole[at..]);
        found.push(at..end);
        at = end;
    }
    found
}

fn ends_an_element(whole: &[u8], cut: usize, length: impl Fn(&[u8]) -> usize) -> bool {
    elements(whole, length).iter().any(|range| range.end == cut)
}

fn record_ends(whole: &[u8]) -> Vec<usize> {
    if whole.starts_with(b"Obj\x01") {
        let block_mark = &whole[whole.len() - 16..];
        return (16..whole.len())
            .filter(|at| whole[..*at].ends_with(block_mark))
            .collect();
    }
    if whole[0] == b'{' {
        return (1..whole.len())
            .filter(|at| whole[at - 1..=*at].contains(&b'\n'))
            .collect();
    }
    let little_endian = |rest: &[u8]| u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
    elements(whole, little_endian)
        .iter()
        .map(|range| range.end)
        .collect()
}

fn declares_no_length(whole: &[u8]) -> bool {
    let size = position(whole, SEGMENT).unwrap() + SEGMENT.len();
    let length = whole[size].leading_zeros() as usize + 1;
    let all_ones = (1 << (7 * length)) - 1;
    big_endian(&whole[size..size + length]) & all_ones == all_ones
}

fn matroska_ends(whole: &[u8]) -> Vec<usize> {
    let elements = elements(whole, |rest| {
        let id_length = rest[0].leading_zeros() as usize + 1;
        let size_length = rest[id_length].leading_zeros() as usize + 1;
        let header = id_length + size_length;
        let largest = (1 << (7 * size_length)) - 1;
        let size = big_endian(&rest[id_length..header]) & largest;
        let id = &rest[..id_length];
        if id == SEGMENT || (id == CLUSTER && size == largest) {
            header
        } else {
            header + size
        }
    });
    elements.iter().map(|range| range.end).collect()
}

fn may_stay_silent(extension: &str, whole: &[u8], cut: usize) -> bool {
    RULES
        .iter()
        .any(|rule| rule.extensions.contains(&extension) && (rule.keeps_silent)(whole, cut))
}

pub fn says_content_is_missing(report: &ConvertReport) -> bool {
    let noted = report
        .note_details
        .iter()
        .any(|detail| SAYS_CONTENT_IS_MISSING.contains(&detail.kind));
    let diagnosed = report.document.as_ref().is_some_and(|document| {
        document.diagnostics.iter().any(|diagnostic| {
            diagnostic
                .reason
                .as_ref()
                .is_some_and(|reason| SAYS_MAIL_IS_MISSING.contains(&&*reason.id))
        })
    });
    noted || diagnosed
}

pub fn silent_cut(extension: &str, whole: &[u8], cut: usize, seen: bool) -> Option<String> {
    (!seen && !may_stay_silent(extension, whole, cut)).then(|| {
        format!(
            "a .{extension} file cut to {cut} of {} bytes is read without a word",
            whole.len()
        )
    })
}

pub fn assert_cut_is_seen(extension: &str, whole: &[u8], cut: usize, seen: bool) {
    if let Some(problem) = silent_cut(extension, whole, cut, seen) {
        panic!("{problem}");
    }
}
