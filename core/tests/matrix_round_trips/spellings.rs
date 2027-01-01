use super::support::{fixture, to, write};
use iqleb_core::{convert, ConvertOptions, CsvOptions, FixedWidths, InputFormat, OutputFormat};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Utf8,
    Utf8Marked,
    Utf16Le,
    Utf16Be,
}

use Encoding::{Utf16Be, Utf16Le, Utf8, Utf8Marked};

impl Encoding {
    fn encode(self, text: &str) -> Vec<u8> {
        let units = || std::iter::once(0xFEFF).chain(text.encode_utf16());
        match self {
            Utf8 => text.as_bytes().to_vec(),
            Utf8Marked => format!("\u{feff}{text}").into_bytes(),
            Utf16Le => units().flat_map(u16::to_le_bytes).collect(),
            Utf16Be => units().flat_map(u16::to_be_bytes).collect(),
        }
    }
}

fn refusal_reason(input: InputFormat, encoding: Encoding) -> Option<&'static str> {
    use InputFormat as I;
    let wide = matches!(encoding, Utf16Le | Utf16Be);
    match input {
        I::Json | I::Jsonl | I::Geojson | I::Ipynb if wide => Some("JSON is read as UTF-8 only"),
        I::Markdown | I::Asciidoc | I::Rst if wide => Some("markup is read as UTF-8 only"),
        I::Xml | I::Gpx | I::Kml | I::Svg | I::Odp if wide => {
            Some("this XML reader takes UTF-8 only")
        }
        I::Eml | I::Mbox if wide => Some("mail headers are ASCII-compatible bytes"),
        I::Stl | I::Obj if wide => Some("text models are ASCII-compatible bytes"),
        I::Rtf | I::Ply | I::Pnm if encoding != Utf8 => {
            Some("the file must start with its ASCII signature")
        }
        _ => None,
    }
}

fn text(path: &str) -> String {
    std::fs::read_to_string(fixture(path))
        .unwrap()
        .replace("\r\n", "\n")
}

fn result(name: &str, bytes: &[u8], options: &ConvertOptions) -> Result<(Vec<u8>, String), String> {
    let dir = tempfile::tempdir().unwrap();
    let source = write(dir.path(), name, bytes);
    let output = dir.path().join(format!("made.{}", options.to.extension()));
    let report =
        convert(&source, &output, options, |_| {}).map_err(|error| format!("{name}: {error}"))?;
    let notes = format!(
        "{:?} {:?} {:?}",
        report.notes, report.note_details, report.document
    );
    Ok((std::fs::read(output).unwrap(), notes))
}

fn every_spelling_converts_alike(name: &str, text: &str, options: &ConvertOptions) {
    let input = InputFormat::from_path(Path::new(name)).unwrap();
    let (expected, expected_notes) = result(name, text.as_bytes(), options).unwrap();
    for encoding in [Utf8, Utf8Marked, Utf16Le, Utf16Be] {
        for line_ending in ["\n", "\r\n"] {
            let mut spelled = text.replace('\n', line_ending);
            if matches!(encoding, Utf16Le | Utf16Be) {
                spelled = spelled.replacen("encoding=\"UTF-8\"", "encoding=\"UTF-16\"", 1);
            }
            let made = result(name, &encoding.encode(&spelled), options);
            let case = format!("{name} as {encoding:?} with {line_ending:?}");
            if let Some(reason) = refusal_reason(input, encoding) {
                assert!(made.is_err(), "{case} converted, but {reason}");
                continue;
            }
            let (output, notes) = made.unwrap_or_else(|error| panic!("{case}: {error}"));
            assert!(output == expected, "{case}: the output differs");
            assert_eq!(notes, expected_notes, "{case}: the notes differ");
        }
    }
}

fn each_converts_alike(cases: &[(&str, &str, OutputFormat)]) {
    for &(name, path, target) in cases {
        every_spelling_converts_alike(name, &text(path), &to(target));
    }
}

#[test]
fn delimited_and_fixed_width_text_converts_alike_in_every_spelling() {
    let people = text("people.csv");
    for (name, delimiter) in [
        ("a.csv", ","),
        ("a.tsv", "\t"),
        ("a.psv", "|"),
        ("a.txt", ";"),
    ] {
        let rows = people.replace(',', delimiter);
        every_spelling_converts_alike(name, &rows, &to(OutputFormat::Jsonl));
    }
    let widths = ConvertOptions {
        csv: CsvOptions {
            fixed_widths: Some(Arc::new(FixedWidths::parse("6,5,8").unwrap())),
            ..Default::default()
        },
        ..to(OutputFormat::Jsonl)
    };
    let rows = "id    name price\n1     Zoë     3.50\n22    نور    10.00\n";
    every_spelling_converts_alike("a.fwf", rows, &widths);
}

#[test]
fn records_convert_alike_in_every_spelling() {
    each_converts_alike(&[
        ("a.json", "people.json", OutputFormat::Csv),
        ("a.jsonl", "people.jsonl", OutputFormat::Csv),
        ("a.xml", "xml_records/arabic.xml", OutputFormat::Jsonl),
        (
            "a.geojson",
            "geodata/gis_export.geojson",
            OutputFormat::Jsonl,
        ),
        ("a.gpx", "geodata/phone.gpx", OutputFormat::Jsonl),
        ("a.kml", "geodata/earth.kml", OutputFormat::Jsonl),
    ]);
    let table =
        "<table>\n<tr><th>id</th><th>name</th></tr>\n<tr><td>1</td><td>أمينة</td></tr>\n</table>\n";
    every_spelling_converts_alike("a.html-tables", table, &to(OutputFormat::Jsonl));
}

#[test]
fn contacts_and_calendars_convert_alike_in_every_spelling() {
    each_converts_alike(&[
        (
            "a.vcf",
            "../people/fixtures/outlook_contacts.vcf",
            OutputFormat::Jsonl,
        ),
        (
            "a.ics",
            "../people/fixtures/thunderbird_calendar.ics",
            OutputFormat::Jsonl,
        ),
    ]);
    let todos = "BEGIN:VCALENDAR\nBEGIN:VTODO\nSUMMARY:Pay\nEND:VTODO\nEND:VCALENDAR\n";
    every_spelling_converts_alike("a.ics", todos, &to(OutputFormat::Jsonl));
}

#[test]
fn documents_convert_alike_in_every_spelling() {
    each_converts_alike(&[
        ("a.md", "markdown/unicode-rtl.md", OutputFormat::Html),
        (
            "a.rtf",
            "../../fuzz/corpus/rtf_import/arabic.rtf",
            OutputFormat::Markdown,
        ),
        ("a.html", "html/arabic-rtl.html", OutputFormat::Markdown),
        ("a.adoc", "markup/arabic-guide.adoc", OutputFormat::Markdown),
        ("a.rst", "markup/arabic-guide.rst", OutputFormat::Markdown),
        ("a.fb2", "fb2/mutanabbi-arabic.fb2", OutputFormat::Markdown),
        ("a.ipynb", "notebook/arabic.ipynb", OutputFormat::Markdown),
        (
            "a.eml",
            "mail/thunderbird-multipart.eml",
            OutputFormat::Markdown,
        ),
        ("a.mbox", "mail/mboxrd.mbox", OutputFormat::Markdown),
    ]);
    let prose = "Première ligne.\nمرحبا بالعالم.\n\nLast paragraph.\n";
    every_spelling_converts_alike("a.txt", prose, &to(OutputFormat::Html));
}

#[test]
fn captions_convert_alike_in_every_spelling() {
    each_converts_alike(&[
        ("a.srt", "captions/arabic.srt", OutputFormat::Vtt),
        ("a.vtt", "captions/rtl-mixed.vtt", OutputFormat::Srt),
        ("a.ass", "captions/arabic.ass", OutputFormat::Srt),
        ("a.ssa", "captions/legacy.ssa", OutputFormat::Srt),
        ("a.lrc", "captions/arabic.lrc", OutputFormat::Srt),
        ("a.ttml", "captions/streaming.ttml", OutputFormat::Srt),
        ("a.sbv", "captions/youtube.sbv", OutputFormat::Srt),
        ("a.sub", "captions/dvd.sub", OutputFormat::Srt),
    ]);
}

#[test]
fn drawings_and_models_convert_alike_in_every_spelling() {
    each_converts_alike(&[
        (
            "a.svg",
            "../../fuzz/corpus/svg_decode/svg_shapes",
            OutputFormat::Png,
        ),
        ("a.stl", "models/cube.ascii.stl", OutputFormat::Obj),
        ("a.obj", "models/cube.obj", OutputFormat::Stl),
        ("a.ply", "models/cube.ascii.ply", OutputFormat::Stl),
        (
            "a.fodp",
            "odp/libreoffice-rtl-arabic.fodp",
            OutputFormat::Png,
        ),
    ]);
    let pixels = "P3\n2 1\n255\n255 0 0\n0 0 255\n";
    every_spelling_converts_alike("a.ppm", pixels, &to(OutputFormat::Png));
}
