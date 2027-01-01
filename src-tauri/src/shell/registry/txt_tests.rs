use super::tests::HkcuSandbox;
use super::*;

fn commands(hkcu: &RegKey, ext: &str) -> Vec<String> {
    let shell = hkcu
        .open_subkey(format!(r"{}\shell", base_key_path(ext)))
        .unwrap();
    shell
        .enum_keys()
        .map(|name| {
            shell
                .open_subkey(format!(r"{}\command", name.unwrap()))
                .and_then(|key| key.get_value(""))
                .unwrap()
        })
        .collect()
}

#[test]
fn a_txt_verb_offers_markdown_and_docx() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    register().unwrap();

    let txt = commands(&hkcu, "txt");
    for token in ["markdown", "docx", "parquet"] {
        assert!(
            txt.iter()
                .any(|command| command.ends_with(&format!("--to {token}"))),
            "{token}: {txt:?}"
        );
    }
    assert!(commands(&hkcu, "csv")
        .iter()
        .any(|command| command.ends_with("--to markdown")));
    let wrapped = compressed_applies_to("gz", Some(OutputFormat::Markdown));
    let expected = ["csv", "tsv", "psv", "txt", "json", "jsonl", "ndjson"]
        .map(|ext| format!(r#"System.FileName:~>".{ext}.gz""#))
        .join(" OR ");
    assert_eq!(wrapped, expected);

    unregister().unwrap();
    assert!(!hkcu_verbs_present());
}

#[test]
fn a_start_adds_the_items_to_a_menu_registered_before_they_existed() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    register().unwrap();
    for ext in std::iter::once("txt").chain(COMPRESSION_EXTENSIONS.iter().copied()) {
        let shell = hkcu
            .open_subkey(format!(r"{}\shell", base_key_path(ext)))
            .unwrap();
        for name in shell.enum_keys().map(Result::unwrap).collect::<Vec<_>>() {
            if name.ends_with("Tomarkdown") || name.ends_with("Todocx") {
                shell.delete_subkey_all(name).unwrap();
            }
        }
    }
    assert!(!commands(&hkcu, "txt").iter().any(|c| c.ends_with("docx")));

    self_heal_if_needed();

    assert!(commands(&hkcu, "txt").iter().any(|c| c.ends_with("docx")));
}
