use std::path::Path;

use iqleb_core::{convert, OutputFormat, OutputFormat::*};

use crate::common::options::options_for;
use crate::common::packages::zip_with;
use crate::common::sqlite::write_db;

pub enum Origin {
    Fixture,
    Written(OutputFormat),
    Text(&'static str),
    Built(fn(&Path)),
}

pub struct Source {
    pub name: &'static str,
    pub origin: Origin,
    pub to: OutputFormat,
}

const fn read(name: &'static str, to: OutputFormat) -> Source {
    Source {
        name,
        origin: Origin::Fixture,
        to,
    }
}

const fn written(name: &'static str, through: OutputFormat, to: OutputFormat) -> Source {
    Source {
        name,
        origin: Origin::Written(through),
        to,
    }
}

const fn text(name: &'static str, content: &'static str, to: OutputFormat) -> Source {
    Source {
        name,
        origin: Origin::Text(content),
        to,
    }
}

const fn built(name: &'static str, write: fn(&Path), to: OutputFormat) -> Source {
    Source {
        name,
        origin: Origin::Built(write),
        to,
    }
}

const PICTURE: &str = "deck-render/references/text-wrap-1.pdfium.png";
const MAILBOX: &str = "From a@example.com Mon Oct 26 10:00:00 2026\nFrom: a@example.com\nSubject: first\nContent-Type: multipart/mixed; boundary=one\n\n--one\nContent-Type: text/plain\n\nThe first message has a few words.\n--one--\n\nFrom b@example.com Mon Oct 26 11:00:00 2026\nFrom: b@example.com\nSubject: second\nContent-Type: multipart/mixed; boundary=two\n\n--two\nContent-Type: text/plain\n\nThe second message has a few more words.\n--two--\n";
const CALENDAR: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//example//EN\r\nBEGIN:VEVENT\r\nUID:1@example.com\r\nDTSTART:20261026T100000Z\r\nSUMMARY:First\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:2@example.com\r\nDTSTART:20261027T100000Z\r\nSUMMARY:Second\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

fn write_database(path: &Path) {
    write_db(
        path.parent().unwrap(),
        path.file_name().unwrap().to_str().unwrap(),
        "create table t(i integer, s text); insert into t values (1, 'one'), (2, 'two');",
    );
}

fn write_comic(path: &Path) {
    let picture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(PICTURE);
    let picture = std::fs::read(picture).unwrap();
    std::fs::write(path, zip_with(&[("page-1.png", &picture)])).unwrap();
}

fn write_icon(path: &Path) {
    let picture = path.with_file_name("icon.ppm");
    let mut bytes = b"P6\n32 32\n255\n".to_vec();
    bytes.extend((0..32 * 32 * 3).map(|at| (at * 7 % 251) as u8));
    std::fs::write(&picture, bytes).unwrap();
    let extension = path.extension().unwrap().to_str().unwrap();
    let options = options_for(OutputFormat::from_extension(extension).unwrap());
    convert(&picture, path, &options, |_| {}).unwrap();
}

pub const SOURCES: &[Source] = &[
    read("people.csv", Jsonl),
    read("people.json", Csv),
    read("people.jsonl", Csv),
    read("people.ods", Csv),
    read("people.parquet", Csv),
    written("people.csv", Tsv, Jsonl),
    written("people.csv", Psv, Jsonl),
    written("people.csv", Msgpack, Csv),
    written("people.csv", Bson, Csv),
    written("people.csv", Cbor, Csv),
    written("people.csv", Xlsx, Csv),
    written("people.csv", Arrow, Csv),
    read("xls/truncatable.xls", Csv),
    read("xlsb/one_damaged_sheet.xlsb", Csv),
    read("orc-type-changes/multi-stripe.orc", Csv),
    read("stata/strl_119_le.dta", Csv),
    read("xpt/numbers_v5.xpt", Csv),
    read("xml_records/catalog.xml", Csv),
    read("people-charsets/iso-8859-11.utf8.vcf", Csv),
    read("geodata/gis_export.geojson", Csv),
    read("geodata/watch.gpx", Csv),
    read("geodata/earth.kml", Csv),
    written("geodata/earth.kml", Kmz, Csv),
    read("docx/interop-libreoffice-writer.docx", Markdown),
    read("odt/libreoffice-word.odt", Markdown),
    read("fb2/gutenberg-alice.fb2", Markdown),
    read("notebook/tutorial-long-outputs.ipynb", Markdown),
    read("mail/thunderbird-multipart.eml", Markdown),
    text("mbox", MAILBOX, Markdown),
    read("html/news-article.html", Markdown),
    read("markup/book-chapter.adoc", Markdown),
    read("markup/python-project-docs.rst", Markdown),
    written("docx/interop-libreoffice-writer.docx", Epub, Markdown),
    written("html/news-article.html", Markdown, Html),
    read("pdf/interop-libreoffice-writer.pdf", Markdown),
    read("odp/libreoffice-presets.odp", Pdf),
    read("pptx/arabic-hebrew-slideshow.ppsx", Pdf),
    read(PICTURE, Bmp),
    written(PICTURE, Jpeg, Png),
    written(PICTURE, Bmp, Png),
    written(PICTURE, Tiff, Png),
    written(PICTURE, Webp, Png),
    written(PICTURE, Gif, Png),
    written(PICTURE, Tga, Png),
    written(PICTURE, Pnm, Png),
    written(PICTURE, Qoi, Png),
    read("caf_au/float32.au", Wav),
    read("caf_au/alac-stereo16.caf", Wav),
    read("m4a/surround16.m4a", Wav),
    read("mp3/cbr_stereo.mp3", Wav),
    read("ogg-vorbis/mono-22050.oga", Wav),
    written("mp3/cbr_stereo.mp3", Wav, Aiff),
    written("mp3/cbr_stereo.mp3", Aiff, Wav),
    written("mp3/cbr_stereo.mp3", Flac, Wav),
    read("video/mkv-h264-flac.mkv", Mp4),
    read("video/mp4-h264-flac.mp4", Mkv),
    read("video/mov-mpeg4-alac.mov", Mkv),
    read("video/webm-av1-vorbis-hdr.webm", Mkv),
    read("video/itunes-h264-aac.m4v", Mkv),
    read("video/phone-h263-amr.3gp", Mov),
    read("video/phone-mpeg4-aac.3g2", Mkv),
    read("video/ts-h264-aac-adts.ts", Mkv),
    read("video/m2ts-avchd-h264-ac3.m2ts", Mkv),
    read("video/vob-mpeg2-ac3.vob", Mkv),
    read("captions/rtl-mixed.srt", Vtt),
    read("captions/rtl-mixed.vtt", Srt),
    read("captions/aegisub.ass", Vtt),
    read("captions/legacy.ssa", Vtt),
    read("captions/multi.lrc", Vtt),
    read("captions/streaming.ttml", Vtt),
    read("captions/youtube.sbv", Vtt),
    read("captions/dvd.sub", Vtt),
    read("codecs/tree.tar", Zip),
    read("codecs/two-frames.lz4", Tar),
    read("archives/windows/explorer.zip", Tar),
    read("archives/sevenz/copy.7z", Tar),
    read("cab/stored.cab", Tar),
    read("iso/plain.iso", Tar),
    written("archives/windows/explorer.zip", TarGz, Zip),
    written("archives/windows/explorer.zip", TarZst, Zip),
    written("archives/windows/explorer.zip", TarXz, Zip),
    written("archives/windows/explorer.zip", TarBz2, Zip),
    read("fonts/latin.ttf", Woff),
    read("fonts/cff.otf", Woff),
    read("fonts/latin.eot", Ttf),
    read("fonts/latin.fonttools.woff", Ttf),
    read("fonts/latin.fonttools.woff2", Ttf),
    read("fonts/cjk-pair.ttc", Ttf),
    read("models/cube.ascii.stl", Obj),
    read("models/cube.ascii.ply", Obj),
    read("models/cube.obj", Stl),
    read("models/cube.binary.stl", Obj),
    read("models/cube.le.ply", Obj),
    read("video/mp4-fragmented.mp4", Mkv),
    read("video/webm-vp8-vorbis-live.webm", Mkv),
    read("fonts/cff-pair.otc", Otf),
    read("codecs/data.csv.bz2", Jsonl),
    read("codecs/data.csv.xz", Jsonl),
    read("codecs/data.csv.zst", Jsonl),
    read("gzip/gzip-named.csv.gz", Jsonl),
    built("ico", write_icon, Png),
    built("icns", write_icon, Png),
    text("rtf", "{\\rtf1\\ansi {\\b Report}\\par The first line.\\par The last line.\\par}\n", Markdown),
    text("ics", CALENDAR, Csv),
    text("svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"20\" height=\"20\" fill=\"red\"/><circle cx=\"30\" cy=\"10\" r=\"8\"/></svg>\n", Png),
    text("txt", "name;city;age\nAda;London;36\nGrace;New York;85\nAlan;Wilmslow;41\n", Jsonl),
    built("sqlite", write_database, Csv),
    built("cbz", write_comic, Pdf),
];
