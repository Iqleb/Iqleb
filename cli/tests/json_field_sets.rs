use crate::common;

use common::{
    core_fixture as fixture, formats_json, inspect_json as inspect, iqleb, run_on, stderr_of,
    write_file,
};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const BASE: &[&str] = &[
    "archive",
    "audio",
    "columns",
    "delimiter",
    "document",
    "encoding",
    "family",
    "font",
    "format",
    "image",
    "inspectedSheet",
    "looksNonTabular",
    "notes",
    "pdf",
    "presentation",
    "rowCount",
    "sample",
    "sheetNames",
    "statsScope",
    "statsScope.complete",
    "statsScope.rows",
    "statsScope.source",
    "subtitle",
    "suggestedDelimiter",
    "video",
];
const COLUMN: &[&str] = &[
    "columns[].arrowType",
    "columns[].name",
    "columns[].stats",
    "columns[].stats.distinct",
    "columns[].stats.distinctExact",
    "columns[].stats.max",
    "columns[].stats.min",
    "columns[].stats.nullCount",
    "columns[].type",
];
const IMAGE: &[&str] = &[
    "image.colorType",
    "image.frames",
    "image.height",
    "image.transparent",
    "image.width",
];
const AUDIO: &[&str] = &[
    "audio.bitDepth",
    "audio.bitrateBps",
    "audio.channels",
    "audio.codec",
    "audio.container",
    "audio.durationSeconds",
    "audio.lossy",
    "audio.sampleRate",
    "audio.tagCount",
];
const ARCHIVE: &[&str] = &[
    "archive.compressedBytes",
    "archive.declaredBytes",
    "archive.directories",
    "archive.encrypted",
    "archive.entries",
    "archive.files",
    "archive.format",
    "archive.hardlinks",
    "archive.methods",
    "archive.singleRoot",
    "archive.special",
    "archive.symlinks",
    "archive.topLevel",
    "archive.topLevelEntries",
    "archive.topLevelEntries[].bytes",
    "archive.topLevelEntries[].directory",
    "archive.topLevelEntries[].files",
    "archive.topLevelEntries[].name",
    "archive.topLevelTruncated",
];
const MODEL: &[&str] = &[
    "model",
    "model.groups",
    "model.hasNormals",
    "model.hasTextureCoordinates",
    "model.hasVertexColours",
    "model.materialLibrary",
    "model.materials",
    "model.objects",
    "model.polygonsTriangulated",
    "model.triangles",
    "model.vertices",
];
const VIDEO: &[&str] = &[
    "video.bitrateBps",
    "video.brand",
    "video.chapterCount",
    "video.container",
    "video.durationSeconds",
    "video.metadataCount",
    "video.remuxTargets",
    "video.streams",
    "video.streams[].bitrateBps",
    "video.streams[].channels",
    "video.streams[].codec",
    "video.streams[].colorRange",
    "video.streams[].editListSegments",
    "video.streams[].frameRate",
    "video.streams[].frameRate.fps",
    "video.streams[].frameRate.variable",
    "video.streams[].hdr",
    "video.streams[].hdr.contentLightLevel",
    "video.streams[].hdr.dolbyVision",
    "video.streams[].hdr.hlg",
    "video.streams[].hdr.masteringDisplay",
    "video.streams[].hdr.pq",
    "video.streams[].height",
    "video.streams[].index",
    "video.streams[].kind",
    "video.streams[].rotationDegrees",
    "video.streams[].sampleRate",
    "video.streams[].selected",
    "video.streams[].width",
];
const FONT: &[&str] = &[
    "font.family",
    "font.format",
    "font.glyphCount",
    "font.license",
    "font.metadataBytes",
    "font.outlines",
    "font.privateBytes",
    "font.style",
    "font.tables",
    "font.tables[].bytes",
    "font.tables[].tag",
    "font.variable",
];
const DOCUMENT: &[&str] = &[
    "document.characters",
    "document.diagnostics",
    "document.footerParagraphs",
    "document.headerParagraphs",
    "document.headings",
    "document.hyperlinks",
    "document.images",
    "document.paragraphs",
    "document.runs",
    "document.sections",
    "document.tables",
    "document.textPreview",
];
const DIAGNOSTIC: &[&str] = &[
    "document.diagnostics[].action",
    "document.diagnostics[].code",
    "document.diagnostics[].construct",
    "document.diagnostics[].fidelityImpact",
    "document.diagnostics[].location",
    "document.diagnostics[].location.object",
    "document.diagnostics[].location.packagePart",
    "document.diagnostics[].location.page",
    "document.diagnostics[].location.slide",
    "document.diagnostics[].message",
    "document.diagnostics[].severity",
];
const PDF: &[&str] = &[
    "pdf.diagnostics",
    "pdf.imageFallbackPages",
    "pdf.images",
    "pdf.pages",
    "pdf.positionedText",
    "pdf.tables",
    "pdf.textPreview",
];
const PRESENTATION: &[&str] = &[
    "presentation.characters",
    "presentation.diagnostics",
    "presentation.diagnostics[].action",
    "presentation.diagnostics[].code",
    "presentation.diagnostics[].construct",
    "presentation.diagnostics[].fidelityImpact",
    "presentation.diagnostics[].location",
    "presentation.diagnostics[].location.object",
    "presentation.diagnostics[].location.packagePart",
    "presentation.diagnostics[].location.page",
    "presentation.diagnostics[].location.slide",
    "presentation.diagnostics[].message",
    "presentation.diagnostics[].severity",
    "presentation.fonts",
    "presentation.groups",
    "presentation.hiddenSlides",
    "presentation.layouts",
    "presentation.masters",
    "presentation.paragraphs",
    "presentation.pictures",
    "presentation.rightToLeftParagraphs",
    "presentation.shapes",
    "presentation.slideHeightEmu",
    "presentation.slideWidthEmu",
    "presentation.slides",
    "presentation.slidesWithNotes",
    "presentation.tables",
    "presentation.textPreview",
    "presentation.themes",
    "presentation.unsupported",
    "presentation.unsupported[].count",
    "presentation.unsupported[].kind",
    "presentation.unsupported[].slides",
];
const SHEET_LISTING: &[&str] = &[
    "count",
    "format",
    "schemaVersion",
    "sheetNames",
    "sheets",
    "sheets[].index",
    "sheets[].name",
    "version",
];
const FORMATS: &[&str] = &[
    "addonRoutes",
    "addonRoutes[].family",
    "addonRoutes[].input",
    "addonRoutes[].options",
    "addonRoutes[].output",
    "compressionExtensions",
    "familyAvailability",
    "familyAvailability.archive",
    "familyAvailability.archive.available",
    "familyAvailability.archive.registeredInput",
    "familyAvailability.archive.registeredOutput",
    "familyAvailability.audio",
    "familyAvailability.audio.available",
    "familyAvailability.audio.registeredInput",
    "familyAvailability.audio.registeredOutput",
    "familyAvailability.document",
    "familyAvailability.document.available",
    "familyAvailability.document.registeredInput",
    "familyAvailability.document.registeredOutput",
    "familyAvailability.font",
    "familyAvailability.font.available",
    "familyAvailability.font.registeredInput",
    "familyAvailability.font.registeredOutput",
    "familyAvailability.model",
    "familyAvailability.model.available",
    "familyAvailability.model.registeredInput",
    "familyAvailability.model.registeredOutput",
    "familyAvailability.image",
    "familyAvailability.image.available",
    "familyAvailability.image.registeredInput",
    "familyAvailability.image.registeredOutput",
    "familyAvailability.presentation",
    "familyAvailability.presentation.available",
    "familyAvailability.presentation.registeredInput",
    "familyAvailability.presentation.registeredOutput",
    "familyAvailability.subtitle",
    "familyAvailability.subtitle.available",
    "familyAvailability.subtitle.registeredInput",
    "familyAvailability.subtitle.registeredOutput",
    "familyAvailability.tabular",
    "familyAvailability.tabular.available",
    "familyAvailability.tabular.registeredInput",
    "familyAvailability.tabular.registeredOutput",
    "familyAvailability.video",
    "familyAvailability.video.available",
    "familyAvailability.video.registeredInput",
    "familyAvailability.video.registeredOutput",
    "formats",
    "formats[].acceptedExtensions",
    "formats[].allowedOutputs",
    "formats[].canonicalFormat",
    "formats[].extensions",
    "formats[].family",
    "formats[].format",
    "formats[].inputOnly",
    "formats[].inspectionOnly",
    "formats[].maturity",
    "formats[].supportsCompression",
    "schemaVersion",
];

fn collect(value: &Value, prefix: &str, paths: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                paths.insert(path.clone());
                collect(child, &path, paths);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(item, &format!("{prefix}[]"), paths);
            }
        }
        _ => {}
    }
}

fn list_sheets(path: &Path) -> Value {
    let output = run_on(&["inspect", "--list-sheets", "--json"], path);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    serde_json::from_slice(&output.stdout).expect("stdout is JSON")
}

fn assert_key_paths(value: &Value, groups: &[&[&str]], label: &str) {
    let mut actual = BTreeSet::new();
    collect(value, "", &mut actual);
    let expected: BTreeSet<String> = groups
        .iter()
        .flat_map(|group| group.iter().map(|path| path.to_string()))
        .collect();
    assert_eq!(
        actual, expected,
        "{label}: the documented key paths in docs/reference/cli.md must change with the output"
    );
}

#[test]
fn inspect_json_key_paths_for_tabular_inputs_are_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "t.csv", "id,name\n1,Amina\n2,\n");
    let semicolons = write_file(dir.path(), "semi.csv", "a;b\n1;2\n");
    let database = dir.path().join("t.db");
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch("CREATE TABLE a (x INTEGER); INSERT INTO a VALUES (1);")
        .unwrap();
    connection.close().unwrap();
    for (label, path) in [
        ("csv", csv),
        ("csv with a suggested delimiter", semicolons),
        ("parquet", fixture("people.parquet")),
        ("orc", fixture("orc-decimals/prices.orc")),
        ("json", fixture("people.json")),
        ("jsonl", fixture("people.jsonl")),
        ("xlsx", fixture("chart-sheets/charted.xlsx")),
        (
            "xls with a hidden sheet",
            fixture("hidden-sheets/hidden_first.xls"),
        ),
        ("ods", fixture("people.ods")),
        ("sqlite", database),
    ] {
        assert_key_paths(&inspect(&path), &[BASE, COLUMN], label);
    }
}

#[test]
fn inspect_json_key_paths_for_documents_and_images_are_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write_file(dir.path(), "w.md", "# T\n\n<div>raw</div>\n");
    let pdf = write_file(dir.path(), "t.pdf", crate::pdf_to_docx::text_pdf("Hello"));
    let png = dir.path().join("t.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]))
        .save(&png)
        .unwrap();

    assert_key_paths(
        &inspect(&markdown),
        &[BASE, DOCUMENT, DIAGNOSTIC],
        "markdown",
    );
    assert_key_paths(
        &inspect(fixture("docx/lo-strong-emphasis.docx")),
        &[BASE, DOCUMENT],
        "docx",
    );
    assert_key_paths(&inspect(&pdf), &[BASE, PDF], "pdf");
    assert_key_paths(&inspect(&png), &[BASE, IMAGE], "png");
    let gif = crate::images_support::animated_gif(dir.path(), "anim.gif");
    assert_key_paths(&inspect(&gif), &[BASE, IMAGE], "gif");
    let wav = write_file(dir.path(), "t.wav", crate::json_contracts::wav());
    assert_key_paths(&inspect(&wav), &[BASE, AUDIO], "wav");
    assert_key_paths(
        &inspect(fixture("video/mov-hevc-aac-rotated.mov")),
        &[BASE, VIDEO],
        "mov",
    );
    assert_key_paths(
        &inspect(fixture("pptx/powerpoint-shaped.pptx")),
        &[BASE, PRESENTATION],
        "pptx",
    );
    let tar = crate::archive_routes::tar_with(dir.path(), "t.tar", &[("a.txt", b"hi")]);
    assert_key_paths(&inspect(&tar), &[BASE, ARCHIVE], "tar");
    assert_key_paths(
        &inspect(fixture("fonts/metadata.woff")),
        &[BASE, FONT],
        "woff",
    );
    let model = dir.path().join("t.obj");
    std::fs::write(&model, "mtllib t.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    assert_key_paths(&inspect(&model), &[BASE, MODEL], "obj");
}

#[test]
fn list_sheets_json_key_paths_and_aliases_are_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("t.db");
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch("CREATE TABLE a (x INTEGER); CREATE TABLE b (y INTEGER);")
        .unwrap();
    connection.close().unwrap();

    for (path, extra, hidden) in [
        (fixture("people.ods"), &["sheets[].kind"][..], false),
        (
            fixture("chart-sheets/charted.xlsx"),
            &["sheets[].kind"],
            false,
        ),
        (
            fixture("hidden-sheets/hidden_first.xls"),
            &["sheets[].kind", "sheets[].hidden"],
            true,
        ),
        (
            database.clone(),
            &["tables", "tables[].index", "tables[].name"],
            false,
        ),
    ] {
        let value = list_sheets(&path);
        assert_key_paths(&value, &[SHEET_LISTING, extra], &path.display().to_string());
        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["version"], value["schemaVersion"]);
        assert_eq!(value["count"], value["sheets"].as_array().unwrap().len());
        assert_eq!(hidden, value["sheets"][0].get("hidden").is_some());
        if let Some(tables) = value.get("tables") {
            assert_eq!(tables, &value["sheets"]);
        }
    }
}

#[test]
fn list_sheets_json_sheet_names_leave_out_sheets_without_cells() {
    let value = list_sheets(&fixture("chart-sheets/charted.xlsx"));
    assert_eq!(value["sheetNames"], serde_json::json!(["Data"]));
    assert_eq!(value["sheets"][0]["kind"], "chart");
    assert_eq!(value["sheets"][1]["name"], "Data");
}

#[test]
fn formats_json_key_paths_and_aliases_are_pinned() {
    let value = formats_json();
    assert_key_paths(&value, &[FORMATS], "formats");
    for entry in value["formats"].as_array().unwrap() {
        assert_eq!(entry["format"], entry["canonicalFormat"]);
        assert_eq!(entry["extensions"], entry["acceptedExtensions"]);
        assert_eq!(
            entry["maturity"].as_array().unwrap().len(),
            entry["allowedOutputs"].as_array().unwrap().len()
        );
    }
    for status in value["familyAvailability"].as_object().unwrap().values() {
        assert_eq!(
            status["available"].as_bool().unwrap(),
            status["registeredInput"].as_bool().unwrap()
                || status["registeredOutput"].as_bool().unwrap()
        );
    }
}

fn convert_summary(args: &[&std::ffi::OsStr]) -> Value {
    let output = iqleb()
        .arg("convert")
        .args(args)
        .arg("--json")
        .output()
        .expect("run iqleb");
    serde_json::from_slice(&output.stdout).expect("stdout is JSON")
}

fn assert_summary_keys(summary: &Value, label: &str) {
    let keys: BTreeSet<&str> = summary
        .as_object()
        .expect("summary is an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "converted",
            "failed",
            "results",
            "schemaVersion",
            "skipped",
            "total",
        ]),
        "{label}"
    );
    assert_eq!(summary["schemaVersion"], 1, "{label}");
}

#[test]
fn every_convert_json_summary_carries_the_schema_version() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "a.csv", "x\n1\n");
    let second = write_file(dir.path(), "b.csv", "x\n2\n");
    let to = [std::ffi::OsStr::new("--to"), std::ffi::OsStr::new("jsonl")];

    let single = convert_summary(&[first.as_os_str(), to[0], to[1]]);
    assert_summary_keys(&single, "one file");
    assert!(single["results"][0].get("noteDetails").is_none());

    let existing = convert_summary(&[first.as_os_str(), to[0], to[1], "--skip-existing".as_ref()]);
    assert_summary_keys(&existing, "skipped");

    let batch = convert_summary(&[
        first.as_os_str(),
        second.as_os_str(),
        to[0],
        to[1],
        "--overwrite".as_ref(),
    ]);
    assert_summary_keys(&batch, "batch");

    let fan_out = convert_summary(&[
        fixture("chart-sheets/charted.xlsx").as_os_str(),
        "--sheet".as_ref(),
        "all".as_ref(),
        "--output-dir".as_ref(),
        dir.path().join("sheets").as_os_str(),
    ]);
    assert_summary_keys(&fan_out, "fan-out");

    let failed = convert_summary(&[dir.path().join("missing.csv").as_os_str()]);
    assert_summary_keys(&failed, "failed");
}

#[test]
fn each_note_lists_its_kind_beside_the_unchanged_text() {
    let dir = tempfile::tempdir().unwrap();
    let semicolons = write_file(dir.path(), "a.csv", "x;y\n1;2\n3;4\n");
    let summary = convert_summary(&[semicolons.as_os_str(), "--to".as_ref(), "jsonl".as_ref()]);
    let result = &summary["results"][0];
    assert!(result["notes"][0]
        .as_str()
        .unwrap()
        .contains("is read with ';' as its delimiter"));
    assert_eq!(
        result["noteDetails"],
        serde_json::json!([{ "kind": "suggestedDelimiter" }])
    );
}

#[test]
fn a_note_lists_its_columns_count_and_key_when_it_has_them() {
    let dir = tempfile::tempdir().unwrap();
    let ids = write_file(dir.path(), "a.csv", "id;qty\n1;007\n2;008\n");
    let summary = convert_summary(&[
        ids.as_os_str(),
        "--to".as_ref(),
        "jsonl".as_ref(),
        "--column-type".as_ref(),
        "qty=int64".as_ref(),
        "--delimiter".as_ref(),
        ";".as_ref(),
    ]);
    let result = &summary["results"][0];
    assert_eq!(result["notes"].as_array().unwrap().len(), 1, "{summary}");
    assert_eq!(
        result["noteDetails"],
        serde_json::json!([{
            "kind": "declaredTypeFallback",
            "columns": ["qty"],
            "count": 2,
            "key": "Int64"
        }])
    );
}
