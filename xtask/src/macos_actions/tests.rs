use std::collections::BTreeMap;
use std::path::Path;

use iqleb_formats::{
    menu_label_for, route_maturity, shell_input_extensions, InputFormat, Maturity, OutputFormat,
    BETA_MENU_SUFFIX, COMPOUND_INPUT_EXTENSIONS, SHELL_EXCLUDED_EXTENSIONS,
};

use super::*;

fn assert_valid_apple_plist_xml(xml: &str, label: &str) {
    assert!(
        xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"),
        "{label} missing XML declaration"
    );
    assert!(
        xml.contains("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">"),
        "{label} missing Apple plist DOCTYPE"
    );
    let mut stack: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        let text = &rest[..lt];
        assert_no_raw_entities(text, label);
        let after_lt = &rest[lt + 1..];
        let gt = after_lt
            .find('>')
            .unwrap_or_else(|| panic!("{label} has unclosed tag"));
        let tag = &after_lt[..gt];
        rest = &after_lt[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let expected = stack
                .pop()
                .unwrap_or_else(|| panic!("{label} unexpected closing tag </{closing}>"));
            assert_eq!(expected, closing, "{label} mismatched closing tag");
        } else if let Some(self_closing) = tag.strip_suffix('/') {
            let name = self_closing
                .split_whitespace()
                .next()
                .expect("self-closing tag name");
            assert!(!name.is_empty(), "{label} empty self-closing tag");
        } else {
            let name = tag.split_whitespace().next().expect("opening tag name");
            assert!(!name.is_empty(), "{label} empty opening tag");
            stack.push(name.to_owned());
        }
    }
    assert_no_raw_entities(rest, label);
    assert!(stack.is_empty(), "{label} unclosed tags: {stack:?}");
}

fn assert_no_raw_entities(text: &str, label: &str) {
    assert!(!text.contains('<'), "{label} contains raw '<' in text");
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        let tail = &rest[amp + 1..];
        let semi = tail
            .find(';')
            .unwrap_or_else(|| panic!("{label} contains unescaped '&'"));
        let entity = &tail[..semi];
        assert!(
            matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos"),
            "{label} unexpected XML entity &{entity};"
        );
        rest = &tail[semi + 1..];
    }
}

#[test]
fn generated_bundle_has_valid_plists_and_expected_metadata() {
    let dir = tempfile::tempdir().expect("tempdir");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/macos/iqleb-quick-action.sh");
    let rows = write_all(dir.path(), &script).expect("write_all");
    assert!(rows > 0);

    let contents = dir.path().join(WORKFLOW_DIR_NAME).join("Contents");
    let info = std::fs::read_to_string(contents.join("Info.plist")).expect("read Info.plist");
    let wflow =
        std::fs::read_to_string(contents.join("document.wflow")).expect("read document.wflow");

    assert_valid_apple_plist_xml(&info, "Info.plist");
    assert_valid_apple_plist_xml(&wflow, "document.wflow");

    assert!(info.contains("<key>NSServices</key>"));
    assert!(info.contains("<string>Convert with Iqleb</string>"));
    assert!(info.contains("<string>runWorkflowAsService</string>"));
    assert!(info.contains("<string>com.apple.finder</string>"));
    assert!(info.contains("<string>public.item</string>"));

    assert!(wflow.contains("<string>com.apple.Automator.servicesMenu</string>"));
    assert!(wflow.contains("<string>com.apple.finder</string>"));
    assert!(wflow.contains("<key>/System/Library/CoreServices/Finder.app</key>"));
    assert!(wflow.contains("<key>serviceApplicationPath</key>\n\t\t<string>/System/Library/CoreServices/Finder.app</string>"));
    assert!(!wflow.contains("/Applications/Iqleb.app"));
    assert!(wflow.contains("<string>com.apple.RunShellScript</string>"));
    assert!(wflow.contains("<key>inputMethod</key>\n\t\t\t\t\t<integer>1</integer>"));
    assert!(wflow.contains("<key>shell</key>\n\t\t\t\t\t<string>/bin/bash</string>"));
    assert!(wflow.contains("[ &quot;$#&quot; -eq 0 ] &amp;&amp; exit 0"));
    assert!(wflow.contains("iqleb-quick-action.sh"));
    assert!(!wflow.contains("<key>ignored</key>"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(contents.join("Resources/iqleb-quick-action.sh"))
            .expect("stat script")
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }
}

#[cfg(unix)]
#[test]
fn runner_treats_status_one_as_already_reported_and_passes_other_statuses_through() {
    let dir = tempfile::tempdir().expect("tempdir");
    let script = dir.path().join("quick-action.sh");
    std::fs::write(&script, "exit \"$1\"\n").expect("write script");
    for (given, expected) in [("0", 0), ("1", 0), ("2", 2), ("127", 127)] {
        let status = std::process::Command::new("/bin/bash")
            .args(["-c", &runner_command(), "runner", given])
            .env_clear()
            .env("HOME", dir.path())
            .env("IQLEB_QUICK_ACTION_SCRIPT", &script)
            .status()
            .expect("run runner command");
        assert_eq!(status.code(), Some(expected), "script status {given}");
    }
}

#[test]
fn formats_tsv_matches_core_formats_registry() {
    let (tsv, count) = formats_tsv();
    let lines: Vec<&str> = tsv.lines().collect();
    assert_eq!(lines.len(), count);

    let mut by_ext: BTreeMap<String, BTreeMap<String, (String, String, usize)>> = BTreeMap::new();
    for line in lines {
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 5, "malformed row: {line}");
        let rank: usize = cols[4].parse().expect("numeric rank");
        let prev = by_ext.entry(cols[0].to_owned()).or_default().insert(
            cols[1].to_owned(),
            (cols[2].to_owned(), cols[3].to_owned(), rank),
        );
        assert!(prev.is_none(), "duplicate row: {line}");
    }

    for excluded in SHELL_EXCLUDED_EXTENSIONS {
        assert!(!by_ext.contains_key(*excluded), "excluded {excluded}");
    }
    for ext in shell_input_extensions() {
        assert!(by_ext.contains_key(ext), "missing extension {ext}");
        let input = InputFormat::from_extension(ext).expect("registered");
        let rows = &by_ext[ext];
        assert!(!rows.contains_key(OutputFormat::MicroDvd.token()));
        if let Some(same) = OutputFormat::from_extension(ext) {
            assert!(!rows.contains_key(same.token()), "{ext} -> {ext}");
        }
        for target in OutputFormat::ALL {
            if target == OutputFormat::MicroDvd || OutputFormat::from_extension(ext) == Some(target)
            {
                continue;
            }
            if iqleb_shell_ext::menu::offers(input, target) {
                let (label, tier, _rank) = rows.get(target.token()).expect("target present");
                let is_beta = route_maturity(input, target) == Some(Maturity::Beta);
                assert_eq!(tier, if is_beta { "beta" } else { "stable" });
                let expected_label = menu_label_for(&[input], target);
                let stripped = expected_label
                    .strip_prefix("to ")
                    .expect("prefix")
                    .strip_suffix(if is_beta { BETA_MENU_SUFFIX } else { "" })
                    .expect("suffix");
                assert_eq!(label, stripped);
            } else {
                assert!(!rows.contains_key(target.token()));
            }
        }
    }

    for compound in COMPOUND_INPUT_EXTENSIONS
        .iter()
        .copied()
        .chain(["tar.gz", "tar.zst", "tar.zstd", "tar.xz", "tar.bz2"])
    {
        assert!(by_ext.contains_key(compound), "missing compound {compound}");
    }
    let txt = by_ext.get("txt").expect("missing txt");
    assert!(txt.contains_key(OutputFormat::Docx.token()));
    assert!(txt.contains_key(OutputFormat::Markdown.token()));
    let tsv_rows = by_ext.get("tsv").expect("missing tsv");
    assert!(tsv_rows["csv"].2 < tsv_rows["pdf"].2);
    let csv_gz = by_ext.get("csv.gz").expect("missing csv.gz");
    assert!(!csv_gz.contains_key("csv"));
    assert!(csv_gz.contains_key("parquet"));
}

#[test]
fn parse_out_dir_accepts_default_and_flag() {
    let root = Path::new("/repo");
    assert_eq!(
        parse_out_dir(&[], root).unwrap(),
        root.join("scripts/macos")
    );
    assert_eq!(
        parse_out_dir(&["--out-dir".into(), "/tmp/out".into()], root).unwrap(),
        Path::new("/tmp/out")
    );
    assert!(parse_out_dir(&["--out-dir".into()], root).is_err());
    assert!(parse_out_dir(&["--unknown".into()], root).is_err());
}
