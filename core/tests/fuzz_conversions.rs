#![cfg(feature = "fuzzing")]

use std::fs;
use std::path::PathBuf;

use iqleb_core::fuzz;

type Entry = fn(&[u8]) -> Result<u64, iqleb_core::IqlebError>;

const TARGETS: [(&str, Entry); 81] = [
    ("xlsx_read", fuzz::read_xlsx),
    ("xls_read", fuzz::read_xls),
    ("xlsb_read", fuzz::read_xlsb),
    ("ods_read", fuzz::read_ods),
    ("avro_read", fuzz::read_avro),
    ("stata_read", fuzz::read_stata),
    ("xpt_read", fuzz::read_xpt),
    ("cab_read", fuzz::read_cab),
    ("iso_read", fuzz::read_iso),
    ("archive_sevenz", fuzz::archive_sevenz),
    ("comic_pdf", fuzz::comic_pdf),
    ("jsonl_read", fuzz::jsonl_read),
    ("text_document", fuzz::text_document),
    ("slide_render", fuzz::slide_render),
    ("pdf_tables", fuzz::pdf_tables),
    ("svg_pdf", fuzz::svg_pdf),
    ("xml_read", fuzz::read_xml),
    ("html_tables_read", fuzz::read_html_tables),
    ("geojson_read", fuzz::read_geojson),
    ("gpx_read", fuzz::read_gpx),
    ("kml_read", fuzz::read_kml),
    ("kmz_read", fuzz::read_kmz),
    ("shapefile_read", fuzz::read_shapefile),
    ("geopackage_read", fuzz::read_geopackage),
    ("pdf_to_docx", fuzz::pdf_to_docx),
    ("pdf_to_pptx", fuzz::pdf_to_pptx),
    ("docx_import", fuzz::docx_import),
    ("markdown_import", fuzz::markdown_import),
    ("html_import", fuzz::html_import),
    ("eml_import", fuzz::eml_import),
    ("mbox_import", fuzz::mbox_import),
    ("lrc_read", fuzz::lrc_read),
    ("asciidoc_import", fuzz::asciidoc_import),
    ("rst_import", fuzz::rst_import),
    ("ass_read", fuzz::ass_read),
    ("ttml_read", fuzz::ttml_read),
    ("sbv_read", fuzz::sbv_read),
    ("microdvd_read", fuzz::microdvd_read),
    ("rtf_import", fuzz::rtf_import),
    ("rtfd_import", fuzz::rtfd_import),
    ("text_clipping_import", fuzz::text_clipping_import),
    ("image_decode", fuzz::image_decode),
    ("tga_decode", fuzz::tga_decode),
    ("pnm_decode", fuzz::pnm_decode),
    ("qoi_decode", fuzz::qoi_decode),
    ("ico_decode", fuzz::ico_decode),
    ("icns_decode", fuzz::icns_decode),
    ("wav_decode", fuzz::wav_decode),
    ("aiff_decode", fuzz::aiff_decode),
    ("flac_decode", fuzz::flac_decode),
    ("font_decode", fuzz::font_decode),
    ("model_decode", fuzz::model_decode),
    ("alac_encode", fuzz::alac_encode),
    ("mp3_decode", fuzz::mp3_decode),
    ("ogg_vorbis_decode", fuzz::ogg_vorbis_decode),
    ("m4a_decode", fuzz::m4a_decode),
    ("caf_decode", fuzz::caf_decode),
    ("au_decode", fuzz::au_decode),
    ("svg_decode", fuzz::svg_decode),
    ("psd_decode", fuzz::psd_decode),
    ("raw_preview_decode", fuzz::raw_preview_decode),
    ("bmff_remux", fuzz::bmff_remux),
    ("matroska_remux", fuzz::matroska_remux),
    ("ts_remux", fuzz::ts_remux),
    ("ps_remux", fuzz::ps_remux),
    ("pptx_inspect", fuzz::pptx_inspect),
    ("odp_import", fuzz::odp_import),
    ("ipynb_import", fuzz::ipynb_import),
    ("srt_read", fuzz::srt_read),
    ("vtt_read", fuzz::vtt_read),
    ("archive_zip", fuzz::archive_zip),
    ("archive_gzip", fuzz::archive_gzip),
    ("archive_tar", fuzz::archive_tar),
    ("archive_targz", fuzz::archive_targz),
    ("archive_zstd", fuzz::archive_zstd),
    ("archive_xz", fuzz::archive_xz),
    ("archive_bzip2", fuzz::archive_bzip2),
    ("archive_lz4", fuzz::archive_lz4),
    ("archive_tarzst", fuzz::archive_tarzst),
    ("archive_tarxz", fuzz::archive_tarxz),
    ("archive_tarbz2", fuzz::archive_tarbz2),
];

fn seeds(target: &str) -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus")
        .join(target);
    let mut seeds: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read(&path).unwrap(),
            )
        })
        .collect();
    seeds.sort();
    seeds
}

#[test]
fn every_full_read_target_starts_from_at_least_ten_seeds() {
    for (target, _) in TARGETS {
        let count = seeds(target).len();
        assert!(count >= 10, "{target} has {count} seeds");
    }
}

#[test]
fn every_committed_seed_returns_a_value_or_a_classified_refusal() {
    for (target, entry) in TARGETS {
        let accepted = seeds(target)
            .iter()
            .filter(|(_, bytes)| entry(bytes).is_ok())
            .count();
        assert!(accepted > 0, "{target} accepts none of its seeds");
    }
}

#[test]
fn the_archive_targets_count_the_conversions_that_succeed() {
    let seed = |target: &str, name: &str| {
        seeds(target)
            .into_iter()
            .find(|(file, _)| file == name)
            .unwrap()
            .1
    };
    assert_eq!(
        fuzz::archive_zip(&seed("archive_zip", "valid_mixed_entries.zip")).unwrap(),
        4
    );
    assert_eq!(
        fuzz::archive_tar(&seed("archive_tar", "valid_mixed_entries.tar")).unwrap(),
        3
    );
    assert_eq!(
        fuzz::archive_targz(&seed("archive_targz", "valid_mixed_entries.tgz")).unwrap(),
        4
    );
    assert!(fuzz::archive_zip(&seed("archive_zip", "ratio_beyond_ceiling.zip")).is_err());
}

#[test]
fn hostile_inputs_are_refusals_not_panics() {
    let hostile: [&[u8]; 4] = [b"", b"\0", &[0xff; 4096], b"PK\x03\x04\0\0\0\0\0\0"];
    for (_, entry) in TARGETS {
        for bytes in hostile {
            let _ = entry(bytes);
        }
    }
}

#[test]
fn the_image_extension_follows_the_magic_bytes() {
    let cases: [(&[u8], &str); 8] = [
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"\xff\xd8\xff\xe0", "jpg"),
        (b"GIF89a", "gif"),
        (b"BM\0\0", "bmp"),
        (b"RIFF\0\0\0\0WEBP", "webp"),
        (b"II*\0", "tiff"),
        (b"MM\0*", "tiff"),
        (b"", "png"),
    ];
    for (bytes, ext) in cases {
        assert_eq!(fuzz::image_extension(bytes), ext, "{bytes:?}");
    }
}

#[test]
fn a_bmp_is_converted_to_png_and_every_other_image_to_bmp() {
    assert_eq!(fuzz::image_output(b"BM\0\0").extension(), "png");
    for bytes in [
        &b"\x89PNG"[..],
        b"\xff\xd8",
        b"GIF8",
        b"RIFF",
        b"II*\0",
        b"",
    ] {
        assert_eq!(fuzz::image_output(bytes).extension(), "bmp", "{bytes:?}");
    }
}

#[test]
fn image_pdf_converts_the_image_decode_seeds_to_pdf() {
    let accepted = seeds("image_decode")
        .iter()
        .filter(|(_, bytes)| fuzz::image_pdf(bytes).is_ok())
        .count();
    assert!(accepted >= 5, "image_pdf accepted {accepted} seeds");
}

#[test]
fn image_pdf_accepts_every_page_option_choice_from_the_last_byte() {
    let (_, png) = seeds("image_decode")
        .into_iter()
        .find(|(name, _)| name == "png_4x4")
        .unwrap();
    for last in 0..=u8::MAX {
        let mut bytes = png.clone();
        bytes.push(last);
        assert!(fuzz::image_pdf(&bytes).is_ok(), "trailing byte {last}");
    }
}

#[test]
fn image_pdf_refuses_hostile_inputs_without_panicking() {
    for bytes in [&b""[..], b"\0", &[0xff; 4096], b"II*\0", b"MM\0*\0\0\0\x08"] {
        assert!(fuzz::image_pdf(bytes).is_err(), "{bytes:?}");
    }
}

#[test]
fn image_pdf_converts_every_well_formed_image_kind_including_bmp() {
    let seeds = seeds("image_decode");
    for name in [
        "png_4x4",
        "bmp_4x4",
        "gif_4x4",
        "jpeg_16x16",
        "tiff_4x4",
        "webp_4x4_lossless",
    ] {
        let (_, bytes) = seeds.iter().find(|(file, _)| file == name).unwrap();
        assert!(fuzz::image_pdf(bytes).is_ok(), "{name}");
    }
}

fn seed(target: &str, name: &str) -> Vec<u8> {
    seeds(target)
        .into_iter()
        .find(|(file, _)| file == name)
        .unwrap_or_else(|| panic!("{target}/{name}"))
        .1
}

fn with_last(bytes: &[u8], last: u8) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes.push(last);
    bytes
}

#[test]
fn comic_pdf_reads_a_7z_archive_as_cb7_and_anything_else_as_cbz() {
    for (name, bytes) in seeds("comic_pdf") {
        let expected = if name.ends_with(".cb7") { "cb7" } else { "cbz" };
        assert_eq!(fuzz::comic_extension(&bytes), expected, "{name}");
    }
    assert_eq!(fuzz::comic_extension(b""), "cbz");
    for name in [
        "sevenz-manga.cb7",
        "sevenz-numbered.cb7",
        "sevenz-single-page.cb7",
    ] {
        assert!(fuzz::comic_pdf(&seed("comic_pdf", name)).is_ok(), "{name}");
    }
}

#[test]
fn text_document_converts_prose_to_every_document_output() {
    let prose = seed("text_document", "prose_not_delimited");
    let mut outputs = Vec::new();
    for last in b'a'..=b'e' {
        let bytes = with_last(&prose, last);
        outputs.push(fuzz::text_document_output(&bytes).extension());
        assert!(fuzz::text_document(&bytes).is_ok(), "trailing {last}");
    }
    outputs.sort_unstable();
    assert_eq!(outputs, ["docx", "epub", "html", "md", "odt"]);
}

#[test]
fn slide_render_picks_the_deck_kind_from_its_bytes() {
    assert_eq!(
        fuzz::slide_extension(&seed("slide_render", "libreoffice-small.odp")),
        "odp"
    );
    assert_eq!(
        fuzz::slide_extension(&seed("slide_render", "powerpoint-shaped")),
        "pptx"
    );
    assert_eq!(fuzz::slide_extension(b""), "pptx");
}

#[test]
fn slide_render_renders_both_deck_kinds_to_every_image_and_pdf_output() {
    let mut rendered = std::collections::BTreeSet::new();
    for (name, bytes) in seeds("slide_render") {
        if fuzz::slide_render(&bytes).is_ok() {
            rendered.insert((
                fuzz::slide_extension(&bytes),
                fuzz::slide_output(&bytes).extension(),
            ));
        } else {
            assert!(
                name != "powerpoint-shaped" && name != "libreoffice-small.odp",
                "{name}"
            );
        }
    }
    for kind in ["odp", "pptx"] {
        assert!(
            rendered.iter().any(|(found, _)| *found == kind),
            "{rendered:?}"
        );
    }
    for output in ["jpg", "pdf", "png"] {
        assert!(
            rendered.iter().any(|(_, found)| *found == output),
            "{rendered:?}"
        );
    }
}

#[test]
fn pdf_tables_extracts_a_table_to_every_table_output() {
    let table = seed("pdf_tables", "rectangular-table.pdf");
    let mut outputs = Vec::new();
    for last in 0..9 {
        let bytes = with_last(&table, b'0' + last);
        outputs.push(fuzz::pdf_table_output(&bytes).extension());
        assert!(
            fuzz::pdf_tables(&bytes).is_ok(),
            "trailing {}",
            bytes[bytes.len() - 1]
        );
    }
    outputs.sort_unstable();
    assert_eq!(
        outputs,
        ["arrow", "csv", "json", "jsonl", "ods", "parquet", "psv", "tsv", "xlsx"]
    );
}

#[test]
fn svg_pdf_writes_both_the_vector_and_the_image_route() {
    let shapes = seed("svg_pdf", "svg_shapes");
    let vector = with_last(&shapes, b'\n');
    let image = with_last(&shapes, b'\t');
    assert_eq!(
        fuzz::svg_pdf_options(&vector).pdf.svg_route(),
        iqleb_core::SvgPdfRoute::Vector
    );
    assert_eq!(
        fuzz::svg_pdf_options(&image).pdf.svg_route(),
        iqleb_core::SvgPdfRoute::Image
    );
    assert!(fuzz::svg_pdf(&vector).is_ok());
    assert!(fuzz::svg_pdf(&image).is_ok());
}

fn deck_naming_presentation_at(end: usize) -> Vec<u8> {
    let marker = b"opendocument.presentation";
    let mut bytes = vec![b'x'; end - marker.len()];
    bytes.extend_from_slice(marker);
    bytes.extend_from_slice(&[b'x'; 64]);
    bytes
}

#[test]
fn slide_render_reads_a_deck_naming_opendocument_presentation_within_128_bytes_as_odp() {
    assert_eq!(
        fuzz::slide_extension(&deck_naming_presentation_at(128)),
        "odp"
    );
}

#[test]
fn slide_render_reads_a_deck_naming_opendocument_presentation_after_128_bytes_as_pptx() {
    assert_eq!(
        fuzz::slide_extension(&deck_naming_presentation_at(129)),
        "pptx"
    );
}

#[test]
fn slide_render_picks_the_output_from_the_input_length() {
    let outputs: Vec<_> = (0..3)
        .map(|len| fuzz::slide_output(&vec![0; len]).extension())
        .collect();
    assert_eq!(outputs, ["png", "jpg", "pdf"]);
}
