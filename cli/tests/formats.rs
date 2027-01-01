use crate::common::{formats_json, run_args, stdout_of};
use crate::formats_plain_text::format_entry;
use iqleb_core::{
    allowed_outputs, InputFormat, COMPOUND_INPUT_EXTENSIONS, COMPRESSION_EXTENSIONS,
    DECOMPRESSED_INPUT_EXTENSIONS, INPUT_EXTENSIONS,
};
use std::collections::HashSet;

#[test]
fn formats_json_emits_a_single_parseable_object_with_schema_version() {
    let value = formats_json();

    assert!(value.is_object(), "top-level should be an object");
    assert_eq!(value["schemaVersion"], 1);

    let formats = value["formats"].as_array().expect("formats array");
    assert!(!formats.is_empty());

    let comp = value["compressionExtensions"]
        .as_array()
        .expect("compressionExtensions array");
    assert_eq!(comp.len(), COMPRESSION_EXTENSIONS.len());

    let families = value["familyAvailability"]
        .as_object()
        .expect("familyAvailability object");
    assert!(families.contains_key("tabular"));
    assert!(families.contains_key("image"));
    assert!(families.contains_key("document"));
    assert!(families.contains_key("presentation"));
    for family in ["audio", "video", "subtitle", "archive", "font", "model"] {
        let status = &families[family];
        assert_eq!(status["available"], true, "{family}");
        assert_eq!(status["registeredInput"], true, "{family}");
        assert_eq!(status["registeredOutput"], true, "{family}");
    }
}

#[test]
fn formats_json_is_deterministic() {
    let output1 = run_args(&["formats", "--json"]);
    let output2 = run_args(&["formats", "--json"]);

    assert!(output1.status.success());
    assert!(output2.status.success());
    assert_eq!(output1.stdout, output2.stdout);
}

#[test]
fn formats_json_covers_every_registered_extension_under_canonical_format() {
    let value = formats_json();
    let formats = value["formats"].as_array().expect("formats array");

    let mut seen_extensions = HashSet::new();
    for entry in formats {
        let canonical = entry["canonicalFormat"]
            .as_str()
            .expect("canonicalFormat string");
        let exts = entry["acceptedExtensions"]
            .as_array()
            .expect("acceptedExtensions array");

        for ext_val in exts {
            let ext = ext_val.as_str().expect("extension string");
            seen_extensions.insert(ext.to_string());
            let mapped_format = InputFormat::from_extension(ext).expect("must map to input format");
            if canonical == "plain-text" {
                assert_eq!(mapped_format, InputFormat::Txt);
                continue;
            }
            if canonical == "text-clipping" {
                assert_eq!(mapped_format, InputFormat::TextClipping);
                continue;
            }
            assert_eq!(
                format!("{mapped_format:?}").to_lowercase(),
                canonical,
                "extension {ext} should map to canonical {canonical}"
            );
        }
    }

    for &ext in INPUT_EXTENSIONS.iter().chain(COMPOUND_INPUT_EXTENSIONS) {
        assert!(
            seen_extensions.contains(ext),
            "INPUT_EXTENSIONS .{ext} missing from formats listing"
        );
    }
    assert_eq!(
        seen_extensions.len(),
        INPUT_EXTENSIONS.len() + COMPOUND_INPUT_EXTENSIONS.len(),
        "formats listing should not contain unregistered extensions"
    );
}

#[test]
fn formats_json_matches_exact_allowed_outputs_and_no_extra_pairs() {
    let value = formats_json();
    let formats = value["formats"].as_array().expect("formats array");

    for entry in formats {
        let canonical = entry["canonicalFormat"].as_str().unwrap();
        let fmt = *InputFormat::ALL
            .iter()
            .find(|format| format!("{format:?}").to_lowercase() == canonical.replace('-', ""))
            .unwrap_or_else(|| panic!("canonical format {canonical} should resolve"));

        let expected_tokens: Vec<&str> = allowed_outputs(fmt).iter().map(|o| o.token()).collect();
        let actual_tokens: Vec<&str> = entry["allowedOutputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();

        assert_eq!(
            actual_tokens, expected_tokens,
            "mismatched allowed outputs for format {canonical}"
        );
    }
}

#[test]
fn formats_json_docx_offers_markdown_plain_text_and_html() {
    let docx = format_entry("docx");

    let outputs: Vec<&str> = docx["allowedOutputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(outputs, ["markdown", "plain-text", "html", "epub", "odt"]);
    assert_eq!(docx["inspectionOnly"], false);
    assert_eq!(docx["inputOnly"], false);
}

#[test]
fn formats_json_input_only_marks_exactly_the_read_only_formats() {
    let value = formats_json();
    let formats = value["formats"].as_array().expect("formats array");
    let read_only = [
        "sqlite",
        "avro",
        "orc",
        "xls",
        "xlsb",
        "dbf",
        "fwf",
        "stata",
        "xpt",
        "xml",
        "html-tables",
        "vcard",
        "icalendar",
        "svg",
        "asciidoc",
        "rst",
        "rtf",
        "rtfd",
        "text-clipping",
        "fb2",
        "ipynb",
        "eml",
        "mbox",
        "psd",
        "raw",
        "cab",
        "iso",
        "oggvorbis",
        "cbz",
        "cb7",
        "mp3",
        "shapefile",
        "geopackage",
        "mpegts",
        "mpegps",
        "eot",
        "ttc",
        "otc",
        "odp",
    ];

    assert_eq!(formats.len(), 115);
    for entry in formats {
        let name = entry["canonicalFormat"].as_str().unwrap();
        assert_eq!(
            entry["inputOnly"],
            read_only.contains(&name),
            "inputOnly for {name}"
        );
    }
}

#[test]
fn cli_reference_input_only_list_matches_the_format_registry() {
    let reference = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/reference/cli.md"),
    )
    .expect("read docs/reference/cli.md");
    let sentence = reference
        .lines()
        .find(|line| line.contains("`inputOnly` is `true` for formats"))
        .expect("inputOnly sentence in cli.md");
    let documented: std::collections::BTreeSet<&str> = sentence
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .expect("parenthesised list")
        .0
        .split(',')
        .map(|name| name.trim().trim_matches('`'))
        .collect();

    let value = formats_json();
    let actual: std::collections::BTreeSet<&str> = value["formats"]
        .as_array()
        .expect("formats array")
        .iter()
        .filter(|entry| entry["inputOnly"] == true)
        .map(|entry| entry["canonicalFormat"].as_str().unwrap())
        .collect();

    assert_eq!(documented, actual);
}

#[test]
fn formats_json_markdown_explicit_plain_text_naming() {
    let markdown = format_entry("markdown");

    let outputs: Vec<&str> = markdown["allowedOutputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();

    assert!(outputs.contains(&"docx"));
    assert!(outputs.contains(&"plain-text"));
    assert!(
        !outputs.contains(&"txt"),
        "plain-text output token must be explicitly plain-text, never txt"
    );
}

#[test]
fn formats_json_presentation_family_reads_pptx_and_odp() {
    let value = formats_json();

    let presentations = value["formats"]
        .as_array()
        .expect("formats array")
        .iter()
        .filter(|entry| entry["family"] == "presentation")
        .collect::<Vec<_>>();
    assert_eq!(presentations.len(), 2);
    assert_eq!(presentations[1]["canonicalFormat"], "pptx");
    assert_eq!(
        presentations[1]["allowedOutputs"],
        serde_json::json!(["png", "jpg", "pdf"])
    );
    assert_eq!(
        presentations[1]["maturity"],
        serde_json::json!(["beta", "beta", "beta"])
    );
    assert_eq!(presentations[1]["inspectionOnly"], false);
    assert_eq!(presentations[0]["canonicalFormat"], "odp");
    assert_eq!(
        presentations[0]["allowedOutputs"],
        serde_json::json!(["png", "jpg", "pdf", "pptx"])
    );
    assert_eq!(
        presentations[0]["maturity"],
        serde_json::json!(["beta", "beta", "beta", "beta"])
    );

    let pres = &value["familyAvailability"]["presentation"];
    assert_eq!(pres["available"], true);
    assert_eq!(pres["registeredInput"], true);
    assert_eq!(pres["registeredOutput"], true);
}

#[test]
fn formats_json_compression_extensions() {
    let value = formats_json();

    let comp: Vec<&str> = value["compressionExtensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();

    for &expected in COMPRESSION_EXTENSIONS {
        assert!(
            comp.contains(&expected),
            "expected compression extension {expected}"
        );
    }

    let formats = value["formats"].as_array().expect("formats array");
    for entry in formats {
        let canonical = entry["canonicalFormat"].as_str().unwrap();
        let supports = entry["supportsCompression"].as_bool().unwrap();
        let decompressed = entry["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|ext| DECOMPRESSED_INPUT_EXTENSIONS.contains(&ext.as_str().unwrap()))
            && canonical != "html-tables";
        assert_eq!(
            supports, decompressed,
            "format {canonical} supportsCompression expected {decompressed}"
        );
    }
}

#[test]
fn formats_without_json_stays_human_readable() {
    let output = run_args(&["formats"]);

    assert!(output.status.success());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("Iqleb format and conversion capabilities"));
    assert!(stdout.contains("Format"));
    assert!(stdout.contains("Family"));
    assert!(stdout.contains("Extensions"));
    assert!(stdout.contains("Allowed outputs"));
    assert!(stdout.contains("docx"));
    assert!(stdout.contains("markdown"));
    assert!(stdout.contains("plain-text"));
    assert!(stdout.contains("presentation"));
    assert!(stdout.contains("video:         supported"));
    assert!(stdout.contains("Compression extensions:"));

    assert!(
        serde_json::from_str::<serde_json::Value>(&stdout).is_err(),
        "human output must not parse as JSON"
    );
}

#[test]
fn formats_help_is_accessible() {
    let output = run_args(&["formats", "--help"]);
    assert!(output.status.success());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("--json"));
    assert!(stdout.contains("Emit the format catalog as a single JSON object"));
}

#[test]

fn formats_human_table_columns_align_and_rule_is_continuous() {
    let output = run_args(&["formats"]);
    assert!(output.status.success());
    let stdout = stdout_of(&output);
    let lines: Vec<&str> = stdout.lines().collect();
    let header = lines
        .iter()
        .position(|l| l.starts_with("Format"))
        .expect("header row");
    let col4 = lines[header].find("Allowed outputs").expect("column 4");
    let rule = lines[header + 1];
    assert!(rule
        .split("  ")
        .all(|s| !s.is_empty() && s.chars().all(|c| c == '-')));
    assert_eq!(rule.rfind("  ").map(|i| i + 2), Some(col4));
    let rows: Vec<&&str> = lines[header + 2..]
        .iter()
        .take_while(|l| !l.is_empty())
        .collect();
    assert!(rows.iter().any(|l| l.starts_with("sqlite")));
    for row in rows {
        assert_eq!(&row[col4 - 2..col4], "  ", "row {row}");
        assert_ne!(row.as_bytes()[col4], b' ', "row {row}");
    }
}

#[test]
fn html_tables_are_listed_with_their_outputs_and_no_extension() {
    let value = formats_json();
    let entry = value["formats"]
        .as_array()
        .expect("formats array")
        .iter()
        .find(|entry| entry["canonicalFormat"] == "html-tables")
        .expect("html-tables entry");
    let outputs: Vec<&str> = allowed_outputs(InputFormat::HtmlTables)
        .iter()
        .map(|output| output.token())
        .collect();
    assert_eq!(entry["family"], "tabular");
    assert_eq!(entry["acceptedExtensions"], serde_json::json!([]));
    assert_eq!(entry["allowedOutputs"], serde_json::json!(outputs));

    let listing = stdout_of(&run_args(&["formats"]));
    let line = listing
        .lines()
        .find(|line| line.starts_with("html-tables "))
        .expect("html-tables line");
    assert!(
        line.replace(" (beta)", "").ends_with(&outputs.join(", ")),
        "{line}"
    );
}
