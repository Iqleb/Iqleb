use iqleb_core::OutputFormat;

use super::shapefile_support::{
    convert_text, files, point, simple_dbf, Bundle, Files, UTM_PRJ, WGS84_PRJ,
};

fn shapes() -> Files {
    files(1, &[point(1.0, 2.0)])
}

fn bundle() -> Bundle {
    Bundle::new(&shapes(), &simple_dbf(1))
}

fn names_differ_by_case(bundle: &Bundle) -> bool {
    !bundle.dir.path().join("LAYER.SHP").exists()
}

fn refusal(bundle: &Bundle) -> String {
    convert_text(&bundle.shp, OutputFormat::Csv)
        .expect_err("two candidates are refused")
        .to_string()
}

const ROW: &str = "geometry,NAME,ID\nPOINT (1 2),f1,1\n";

#[test]
fn mixed_case_extensions_are_found() {
    let bundle = bundle()
        .without("shx")
        .without("dbf")
        .with("Shx", &shapes().shx)
        .with("dBF", &simple_dbf(1))
        .with("Prj", WGS84_PRJ.as_bytes())
        .with("cPg", b"UTF-8");
    assert_eq!(convert_text(&bundle.shp, OutputFormat::Csv).unwrap(), ROW);
    assert!(convert_text(&bundle.shp, OutputFormat::Geojson).is_ok());
    let bundle = bundle.with("cPg", b"no such page");
    assert!(refusal(&bundle).contains("no such page"));
}

#[test]
fn two_files_for_one_extension_are_refused_by_name() {
    for (extension, other, bytes) in [
        ("shx", "SHX", shapes().shx),
        ("dbf", "Dbf", simple_dbf(1)),
        ("prj", "PRJ", UTM_PRJ.as_bytes().to_vec()),
        ("cpg", "Cpg", b"UTF-8".to_vec()),
    ] {
        let bundle = bundle().with(extension, &bytes).with(other, &bytes);
        if !names_differ_by_case(&bundle) {
            assert_eq!(convert_text(&bundle.shp, OutputFormat::Csv).unwrap(), ROW);
            continue;
        }
        let message = refusal(&bundle);
        for name in [extension, other] {
            assert!(message.contains(&format!("'layer.{name}'")), "{message}");
        }
    }
}

#[test]
fn only_files_with_the_same_name_count() {
    let bundle = bundle();
    for name in ["layer.shp.SHX", "layer2.SHX", "shx", ".SHX"] {
        std::fs::write(bundle.dir.path().join(name), b"other").unwrap();
    }
    if names_differ_by_case(&bundle) {
        std::fs::write(bundle.dir.path().join("Layer.SHX"), b"other").unwrap();
        std::fs::create_dir(bundle.dir.path().join("layer.SHX")).unwrap();
    }
    assert_eq!(convert_text(&bundle.shp, OutputFormat::Csv).unwrap(), ROW);
}

#[test]
fn a_shp_named_in_another_case_finds_its_siblings_where_names_ignore_case() {
    let bundle = bundle();
    let shp = bundle.dir.path().join("LAYER.SHP");
    if shp.exists() {
        assert_eq!(convert_text(&shp, OutputFormat::Csv).unwrap(), ROW);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_finds_its_siblings() {
    use std::os::unix::ffi::OsStrExt;
    let name = |extension: &str| {
        let mut name = b"caf\xE9.".to_vec();
        name.extend(extension.as_bytes());
        std::ffi::OsStr::from_bytes(&name).to_owned()
    };
    let dir = tempfile::tempdir().unwrap();
    let shp = dir.path().join(name("shp"));
    std::fs::write(&shp, shapes().shp).unwrap();
    std::fs::write(dir.path().join(name("Shx")), shapes().shx).unwrap();
    std::fs::write(dir.path().join(name("Dbf")), simple_dbf(1)).unwrap();
    assert_eq!(convert_text(&shp, OutputFormat::Csv).unwrap(), ROW);
}
