use iqleb_core::OutputFormat::{self, *};

use crate::common::edge_cases::{assert_cut, refused, run};
use crate::edge_cases_samples::*;

struct Case {
    name: &'static str,
    to: OutputFormat,
    header: usize,
    sample: fn() -> Vec<u8>,
    inspect_refuses: bool,
    foreign: [&'static [u8]; 2],
    single_bytes: &'static [u8],
    last_cuts: usize,
}

const fn binary(
    name: &'static str,
    to: OutputFormat,
    header: usize,
    sample: fn() -> Vec<u8>,
) -> Case {
    Case {
        name,
        to,
        header,
        sample,
        inspect_refuses: true,
        foreign: [b"plain words in a binary file\n", b"GIF89a\x01\x00\x01\x00"],
        single_bytes: &[0x00, b'P', b'%', b'{', 0xFF],
        last_cuts: 24,
    }
}

const fn compressed(
    name: &'static str,
    to: OutputFormat,
    header: usize,
    sample: fn() -> Vec<u8>,
) -> Case {
    Case {
        inspect_refuses: false,
        ..binary(name, to, header, sample)
    }
}

const fn media(
    name: &'static str,
    to: OutputFormat,
    header: usize,
    sample: fn() -> Vec<u8>,
) -> Case {
    Case {
        foreign: [
            b"plain words in a media file\n",
            b"PK\x03\x04\x14\x00\x00\x00",
        ],
        single_bytes: &[0x00, b'R', b'f', b'O', 0x47, 0xFF],
        last_cuts: 8,
        ..binary(name, to, header, sample)
    }
}

impl Case {
    fn settles(&self, bytes: &[u8]) {
        run(self.name, bytes, self.to);
    }

    fn assert_refused(&self, bytes: &[u8]) {
        if self.inspect_refuses {
            refused(self.name, bytes, self.to);
        } else {
            let converted = run(self.name, bytes, self.to).converted;
            assert!(
                converted.is_err(),
                "convert accepted {}: {}",
                self.name,
                bytes.escape_ascii()
            );
        }
    }

    fn settles_patched(&self, whole: &[u8], at: usize, value: &[u8]) {
        let mut bytes = whole.to_vec();
        let end = bytes.len().min(at + value.len());
        let start = at.min(end);
        bytes[start..end].copy_from_slice(&value[..end - start]);
        self.settles(&bytes);
    }

    fn settles_extreme_words(&self, whole: &[u8], at: usize) {
        for value in [u32::MAX, i32::MAX as u32, 0x8000_0000] {
            self.settles_patched(whole, at, &value.to_le_bytes());
            self.settles_patched(whole, at, &value.to_be_bytes());
        }
    }

    fn the_unchanged_file_converts(&self) {
        let outcome = run(self.name, &(self.sample)(), self.to);
        outcome.inspected.expect(self.name);
        outcome.converted.expect(self.name);
        assert!(!outcome.output.is_empty(), "{}", self.name);
    }

    fn the_unchanged_file_converts_but_is_not_inspected(&self) {
        let outcome = run(self.name, &(self.sample)(), self.to);
        assert!(outcome.inspected.is_err(), "{}", self.name);
        outcome.converted.expect(self.name);
        assert!(!outcome.output.is_empty(), "{}", self.name);
    }

    fn empty_and_single_byte_files_are_refused(&self) {
        self.assert_refused(b"");
        for byte in self.single_bytes {
            self.assert_refused(&[*byte]);
        }
    }

    fn foreign_and_garbage_content_is_refused(&self) {
        for bytes in self.foreign {
            self.assert_refused(bytes);
        }
        self.assert_refused(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR");
        self.assert_refused(&[0x5A; 2048]);
        self.assert_refused(&[0x00; 2048]);
    }

    fn a_truncated_header_is_refused(&self) {
        let whole = (self.sample)();
        for length in 0..self.header {
            self.assert_refused(&whole[..length]);
        }
    }

    fn later_truncations_return_a_clean_result(&self) {
        let whole = (self.sample)();
        for length in (self.header..whole.len()).step_by(whole.len() / 61 + 1) {
            assert_cut(self.name, &whole, length, self.to);
        }
        for back in 1..self.last_cuts {
            assert_cut(self.name, &whole, whole.len() - back, self.to);
        }
    }

    fn damaged_bytes_return_a_clean_result(&self) {
        let whole = (self.sample)();
        let tail = whole.len().saturating_sub(64);
        let edges = (0..64.min(whole.len())).chain(tail..whole.len());
        for at in edges.chain((64..tail).step_by(whole.len() / 61 + 1)) {
            for value in [0x00, 0x7F, 0xFF] {
                self.settles_patched(&whole, at, &[value]);
            }
        }
    }

    fn extreme_words_return_a_clean_result(&self) {
        let whole = (self.sample)();
        let end = whole.len() - 3;
        let edges = (0..64.min(end)).chain(whole.len().saturating_sub(64)..end);
        for at in edges.step_by(4) {
            self.settles_extreme_words(&whole, at);
        }
    }

    fn damaged_leading_bytes_return_a_clean_result(&self) {
        let whole = (self.sample)();
        for at in 0..96 {
            for value in [0x00, 0x7F, 0xFF] {
                self.settles_patched(&whole, at, &[value]);
            }
        }
    }

    fn extreme_words_in_the_leading_bytes_return_a_clean_result(&self) {
        let whole = (self.sample)();
        for at in (0..192).step_by(4) {
            self.settles_extreme_words(&whole, at);
        }
    }
}

macro_rules! behaviours {
    ([$($behaviour:ident)+]) => {
        $(#[test]
        fn $behaviour() {
            CASE.$behaviour();
        })+
    };
}

macro_rules! formats {
    ($behaviours:tt $($format:ident: $case:expr;)+) => {
        $(mod $format {
            use super::*;

            const CASE: Case = $case;
            behaviours!($behaviours);
        })+
    };
}

macro_rules! fixture {
    ($path:literal) => {
        || {
            std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/",
                $path
            ))
            .unwrap()
        }
    };
}

formats! {
    [
        the_unchanged_file_converts
        empty_and_single_byte_files_are_refused
        foreign_and_garbage_content_is_refused
        a_truncated_header_is_refused
        later_truncations_return_a_clean_result
        damaged_bytes_return_a_clean_result
        extreme_words_return_a_clean_result
    ]
    arrow_ipc: binary("case.arrow", Csv, 12, || from_csv(Arrow));
    avro: binary("case.avro", Csv, 16, avro_records);
    bmp: binary("case.bmp", Png, 8, || bitmap(8));
    bzip2: compressed("case.txt.bz2", Zip, 4, || from_zip(Bz2));
    cb7: compressed("case.cb7", Pdf, 32, comic);
    docx: binary("case.docx", Markdown, 64, fixture!("docx/interop-libreoffice-writer.docx"));
    eot: binary("case.eot", Ttf, 8, fixture!("fonts/latin.eot"));
    epub: binary("case.epub", Markdown, 64, || book(&BOOK));
    gif: binary("case.gif", Bmp, 8, || from_bitmap(Gif));
    gzip: compressed("case.txt.gz", Zip, 4, || from_zip(Gz));
    icns: binary("case.icns", Bmp, 8, || run("seed.bmp", &bitmap(16), Icns).output);
    ico: binary("case.ico", Bmp, 8, || from_bitmap(Ico));
    jpeg: binary("case.jpg", Bmp, 8, || from_bitmap(Jpeg));
    lz4: compressed("case.lz4", Zip, 4, || from_zip(Lz4));
    m4a: binary("case.m4a", Wav, 8, fixture!("m4a/gaps16.m4a"));
    m4v: binary("case.m4v", Mp4, 8, fixture!("video/itunes-h264-aac.m4v"));
    mov: binary("case.mov", Mp4, 8, fixture!("video/mov-hevc-aac-rotated.mov"));
    mpegps: binary("case.mpg", Mp4, 8, fixture!("video/mpg-mpeg2-mp2.mpg"));
    odp: binary("case.odp", Pdf, 64, fixture!("odp/libreoffice-bullets.odp"));
    ods: binary("case.ods", Csv, 64, || from_csv(Ods));
    odt: binary("case.odt", Markdown, 8, fixture!("odt/pandoc-notes.odt"));
    orc: binary("case.orc", Csv, 16, fixture!("orc-generated/mixed_us_uncompressed.orc"));
    parquet: binary("case.parquet", Csv, 12, || from_csv(Parquet));
    pdf: binary("case.pdf", PlainText, 9, fixture!("pdf/representative.pdf"));
    png: binary("case.png", Bmp, 8, || from_bitmap(Png));
    pnm: binary("case.ppm", Bmp, 8, || from_bitmap(Pnm));
    pptx: binary("case.pptx", Pdf, 64, fixture!("pptx/libreoffice-export.pptx"));
    psd: binary("case.psd", Png, 8, photoshop);
    qoi: binary("case.qoi", Bmp, 8, || from_bitmap(Qoi));
    raw: binary("case.dng", Png, 8, camera_raw);
    sqlite: binary("case.sqlite", Csv, 100, database);
    tga: binary("case.tga", Bmp, 8, || from_bitmap(Tga));
    three_g2: binary("case.3g2", Mp4, 8, fixture!("video/phone-mpeg4-aac.3g2"));
    three_gp: binary("case.3gp", Mp4, 8, fixture!("video/phone-h263-amr.3gp"));
    tiff: binary("case.tiff", Bmp, 8, || from_bitmap(Tiff));
    webp: binary("case.webp", Bmp, 8, || from_bitmap(Webp));
    xls: binary("case.xls", Csv, 8, fixture!("xls/plain.xls"));
    xlsb: binary("case.xlsb", Csv, 8, fixture!("xlsb/one_damaged_sheet.xlsb"));
    xlsx: binary("case.xlsx", Csv, 64, || from_csv(Xlsx));
    xz: compressed("case.txt.xz", Zip, 4, || from_zip(Xz));
    zstd: compressed("case.txt.zst", Zip, 4, || from_zip(Zst));
}

formats! {
    [
        the_unchanged_file_converts_but_is_not_inspected
        empty_and_single_byte_files_are_refused
        foreign_and_garbage_content_is_refused
        a_truncated_header_is_refused
        later_truncations_return_a_clean_result
        damaged_bytes_return_a_clean_result
        extreme_words_return_a_clean_result
    ]
    otc: binary("case.otc", Otf, 8, fixture!("fonts/cff-pair.otc"));
    ttc: binary("case.ttc", Ttf, 8, fixture!("fonts/mixed.ttc"));
}

formats! {
    [
        the_unchanged_file_converts
        empty_and_single_byte_files_are_refused
        foreign_and_garbage_content_is_refused
        a_truncated_header_is_refused
        later_truncations_return_a_clean_result
        damaged_bytes_return_a_clean_result
        extreme_words_return_a_clean_result
    ]
    cab: compressed("case.cab", Zip, 36, fixture!("cab/mszip.cab"));
    sevenz: compressed("case.7z", Zip, 4, || from_zip(SevenZ));
    tar_bz2: compressed("case.tar.bz2", Zip, 4, || from_zip(TarBz2));
    tar_xz: compressed("case.tar.xz", Zip, 4, || from_zip(TarXz));
    tar_zst: compressed("case.tar.zst", Zip, 4, || from_zip(TarZst));
}

formats! {
    [
        the_unchanged_file_converts
        empty_and_single_byte_files_are_refused
        foreign_and_garbage_content_is_refused
        later_truncations_return_a_clean_result
        damaged_bytes_return_a_clean_result
        extreme_words_return_a_clean_result
    ]
    iso: compressed("case.iso", Zip, 2048, fixture!("iso/plain.iso"));
}

formats! {
    [
        the_unchanged_file_converts
        empty_and_single_byte_files_are_refused
        foreign_and_garbage_content_is_refused
        a_truncated_header_is_refused
        later_truncations_return_a_clean_result
        damaged_leading_bytes_return_a_clean_result
        extreme_words_in_the_leading_bytes_return_a_clean_result
    ]
    aiff: media("case.aiff", Wav, 54, || from_wav(Aiff));
    au: media("case.au", Wav, 24, || from_wav(Au));
    caf: media("case.caf", Wav, 52, || from_wav(Caf));
    flac: media("case.flac", Wav, 42, || from_wav(Flac));
    mkv: media("case.mkv", Mp4, 32, fixture!("video/mkv-h264-flac.mkv"));
    mp3: media("case.mp3", Wav, 4, fixture!("mp3/cbr_stereo.mp3"));
    mp4: media("case.mp4", Mkv, 32, fixture!("video/mp4-h264-aac.mp4"));
    mpegts: media("case.ts", Mp4, 188, fixture!("video/ts-h264-aac-adts.ts"));
    ogg: media("case.ogg", Wav, 58, fixture!("ogg-vorbis/mono-22050.oga"));
    wav: media("case.wav", Flac, 44, wave);
    webm: media("case.webm", Mkv, 32, fixture!("video/webm-vp8-vorbis.webm"));
}

#[test]
fn an_epub_with_a_missing_part_is_refused() {
    for parts in [&BOOK[..1], &BOOK[..2]] {
        refused("case.epub", &book(parts), Markdown);
    }
    let cut = book(&[BOOK[0], BOOK[1], ("book.opf", "<package")]);
    refused("case.epub", &cut, Markdown);
}

#[test]
fn a_wav_with_zero_channels_alignment_depth_or_rate_is_refused() {
    for at in [22, 32, 34] {
        let mut bytes = wave();
        bytes[at..at + 2].fill(0);
        refused("case.wav", &bytes, Flac);
    }
    let mut bytes = wave();
    bytes[24..28].fill(0);
    assert!(run("case.wav", &bytes, Flac).converted.is_err());
}
