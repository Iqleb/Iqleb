use super::tests::HkcuSandbox;
use super::*;

#[test]
fn open_in_excel_comes_first_for_one_parquet_sqlite_or_json_file() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let exe = std::env::current_exe().unwrap().display().to_string();
    for ext in ["parquet", "db", "sqlite", "sqlite3", "json"] {
        let shell = hkcu
            .open_subkey(format!(r"{}\shell", base_key_path(ext)))
            .unwrap();
        assert_eq!(shell.enum_keys().next().unwrap().unwrap(), "00OpenInExcel");
        let item = shell.open_subkey("00OpenInExcel").unwrap();
        let value = |name| item.get_value::<String, _>(name);
        assert_eq!(value("MUIVerb").unwrap(), "Open in Excel");
        assert_eq!(value("MultiSelectModel").unwrap(), "Single");
        assert!(value("AppliesTo").is_err());
        let command: String = item.open_subkey("command").unwrap().get_value("").unwrap();
        assert_eq!(command, format!("\"{exe}\" open-in-excel \"%1\""));
    }
    for ext in ["csv", "jsonl", "xlsx", "txt", "geojson"] {
        assert!(hkcu.open_subkey(open_in_excel_path(ext)).is_err(), "{ext}");
    }
    let wrapped = hkcu.open_subkey(open_in_excel_path("gz")).unwrap();
    assert_eq!(
        wrapped.get_value::<String, _>("AppliesTo").unwrap(),
        r#"System.FileName:~>".json.gz""#
    );
}

#[test]
fn a_start_adds_the_item_to_a_menu_registered_before_it_existed() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for ext in ["parquet", "gz"] {
        hkcu.delete_subkey_all(open_in_excel_path(ext)).unwrap();
        self_heal_if_needed();
        assert!(hkcu.open_subkey(open_in_excel_path(ext)).is_ok(), "{ext}");
    }
}
