use std::fs;
use std::path::Path;

use crate::fuzz_smoke::seeds::{committed_corpus, conformance_seeds, formats, stage_corpus};

const MANIFEST: &str = r#"{"sources":[
 {"id":"a","files":[
  {"path":"x/one.xlsx","size":10},
  {"path":"x/two.XLSX","size":20},
  {"path":"x/big.xlsx","size":9999},
  {"path":"x/gone.xlsx","size":10},
  {"path":"x/three.ods","size":10},
  {"path":"stream/four","ext":"arrow","size":10}]},
 {"id":"b","files":[{"path":"y/five.xlsx","size":10}]}]}"#;

fn cache(dir: &Path) {
    for (source, path) in [
        ("a", "x/one.xlsx"),
        ("a", "x/two.XLSX"),
        ("a", "x/big.xlsx"),
        ("a", "x/three.ods"),
        ("a", "stream/four"),
        ("b", "y/five.xlsx"),
    ] {
        let file = dir.join(source).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"seed").unwrap();
    }
}

#[test]
fn conformance_seeds_match_the_format_and_the_size_cap() {
    let dir = tempfile::tempdir().unwrap();
    cache(dir.path());
    let seeds = conformance_seeds(MANIFEST, dir.path(), "xlsx_read", 100).unwrap();
    let names: Vec<_> = seeds
        .iter()
        .map(|p| {
            p.strip_prefix(dir.path())
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/")
        })
        .collect();
    assert_eq!(names, ["a/x/one.xlsx", "a/x/two.XLSX", "b/y/five.xlsx"]);
}

#[test]
fn a_staged_extension_selects_the_file_for_that_format() {
    let dir = tempfile::tempdir().unwrap();
    cache(dir.path());
    assert_eq!(
        conformance_seeds(MANIFEST, dir.path(), "arrow_ipc_read", 100)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        conformance_seeds(MANIFEST, dir.path(), "ods_read", 100)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn targets_without_a_format_get_no_conformance_seeds() {
    let dir = tempfile::tempdir().unwrap();
    cache(dir.path());
    assert_eq!(formats("detect_format"), &[] as &[&str]);
    assert!(
        conformance_seeds(MANIFEST, dir.path(), "detect_format", 100)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn every_new_full_read_target_has_formats() {
    for target in [
        "xlsx_read",
        "xls_read",
        "xlsb_read",
        "ods_read",
        "avro_read",
        "pdf_to_docx",
        "pdf_to_pptx",
        "docx_import",
        "epub_import",
        "fb2_import",
        "odp_import",
        "odt_import",
        "ipynb_import",
        "eml_import",
        "mbox_import",
        "markdown_import",
        "rtf_import",
        "rtfd_import",
        "text_clipping_import",
        "html_import",
        "lrc_read",
        "asciidoc_import",
        "rst_import",
        "ass_read",
        "ttml_read",
        "sbv_read",
        "microdvd_read",
        "image_decode",
        "tga_decode",
        "pnm_decode",
        "qoi_decode",
        "ico_decode",
        "icns_decode",
        "wav_decode",
        "aiff_decode",
        "flac_decode",
        "mp3_decode",
        "ogg_vorbis_decode",
        "svg_decode",
        "psd_decode",
        "bmff_remux",
        "matroska_remux",
        "ts_remux",
        "ps_remux",
        "pptx_inspect",
        "srt_read",
        "vtt_read",
        "raw_preview_decode",
        "archive_zip",
        "archive_gzip",
        "archive_tar",
        "archive_targz",
        "archive_zstd",
        "archive_xz",
        "archive_bzip2",
        "archive_lz4",
        "archive_tarzst",
        "archive_tarxz",
        "archive_tarbz2",
    ] {
        assert!(!formats(target).is_empty(), "{target}");
    }
}

#[test]
fn image_pdf_takes_the_image_formats_and_the_committed_image_decode_seeds() {
    assert_eq!(formats("image_pdf"), formats("image_decode"));
    let fuzz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/fuzz");
    let committed = committed_corpus(&fuzz, "image_pdf");
    assert_eq!(committed, fuzz.join("corpus").join("image_decode"));
    assert!(fs::read_dir(&committed).unwrap().count() > 0);
    assert_eq!(
        committed_corpus(&fuzz, "image_header"),
        fuzz.join("corpus").join("image_header")
    );
}

#[test]
fn a_broken_manifest_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(conformance_seeds("not json", dir.path(), "xlsx_read", 1).is_err());
}

#[test]
fn staging_copies_committed_seeds_then_extras_without_touching_the_sources() {
    let dir = tempfile::tempdir().unwrap();
    let committed = dir.path().join("committed");
    fs::create_dir_all(&committed).unwrap();
    fs::write(committed.join("b"), b"B").unwrap();
    fs::write(committed.join("a"), b"A").unwrap();
    let extra = dir.path().join("extra");
    fs::write(&extra, b"E").unwrap();
    let staged = dir.path().join("staged");
    assert_eq!(
        stage_corpus(&staged, &committed, std::slice::from_ref(&extra)).unwrap(),
        3
    );
    let read = |n: &str| fs::read(staged.join(n)).unwrap();
    assert_eq!(
        (read("seed-00000"), read("seed-00001"), read("seed-00002")),
        (b"A".to_vec(), b"B".to_vec(), b"E".to_vec())
    );
    assert_eq!(fs::read(&extra).unwrap(), b"E");
    assert_eq!(fs::read_dir(&committed).unwrap().count(), 2);
}

#[test]
fn staging_without_a_committed_directory_uses_only_the_extras() {
    let dir = tempfile::tempdir().unwrap();
    let extra = dir.path().join("e");
    fs::write(&extra, b"E").unwrap();
    let staged = dir.path().join("s");
    assert_eq!(
        stage_corpus(&staged, &dir.path().join("none"), &[extra]).unwrap(),
        1
    );
}

#[cfg(target_os = "linux")]
#[test]
fn directories_follow_the_environment_then_the_user_cache() {
    use crate::fuzz_smoke::seeds::{default_artifacts, default_cache};

    let env = |name: &str| match name {
        "IQLEB_CORPUS_CACHE" => Some("/corpus".into()),
        "IQLEB_FUZZ_ARTIFACTS" => Some("/arts".into()),
        _ => None,
    };
    assert_eq!(default_cache(env, None).unwrap().to_str(), Some("/corpus"));
    assert_eq!(
        default_artifacts(env, None).unwrap().to_str(),
        Some("/arts")
    );
    let none = |_: &str| None;
    let home = Some("/home/u".into());
    assert_eq!(
        default_cache(none, home.clone()).unwrap().to_str(),
        Some("/home/u/.cache/iqleb-corpus")
    );
    assert_eq!(
        default_artifacts(none, home).unwrap().to_str(),
        Some("/home/u/.cache/iqleb-fuzz-artifacts")
    );
    let xdg = |name: &str| (name == "XDG_CACHE_HOME").then(|| "/xdg".into());
    assert_eq!(
        default_cache(xdg, None).unwrap().to_str(),
        Some("/xdg/iqleb-corpus")
    );
    assert!(default_artifacts(none, None).is_none());
}

#[test]
fn a_file_exactly_at_the_cap_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    cache(dir.path());
    let seeds = conformance_seeds(MANIFEST, dir.path(), "ods_read", 10).unwrap();
    assert_eq!(seeds.len(), 1);
    assert!(conformance_seeds(MANIFEST, dir.path(), "ods_read", 9)
        .unwrap()
        .is_empty());
}

#[test]
fn conformance_seeds_are_sorted_whatever_the_manifest_order() {
    let manifest = r#"{"sources":[
     {"id":"z","files":[{"path":"b.avro","size":1},{"path":"a.avro","size":1}]},
     {"id":"a","files":[{"path":"c.avro","size":1}]}]}"#;
    let dir = tempfile::tempdir().unwrap();
    for (source, name) in [("z", "b.avro"), ("z", "a.avro"), ("a", "c.avro")] {
        fs::create_dir_all(dir.path().join(source)).unwrap();
        fs::write(dir.path().join(source).join(name), b"s").unwrap();
    }
    let seeds = conformance_seeds(manifest, dir.path(), "avro_read", 10).unwrap();
    let mut sorted = seeds.clone();
    sorted.sort();
    assert_eq!(seeds, sorted);
    assert_eq!(seeds.len(), 3);
}
