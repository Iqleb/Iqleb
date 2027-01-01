use super::*;
use crate::shell::registry::tests::HkcuSandbox;

const DIR: &str = r"C:\Users\test\AppData\Local\Iqleb";

fn store(text: &str, vtype: RegType) -> Vec<u8> {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    open()
        .unwrap()
        .set_raw_value(
            "Path",
            &RegValue {
                bytes: bytes.clone().into(),
                vtype,
            },
        )
        .unwrap();
    bytes
}

fn stored() -> RegValue<'static> {
    open().unwrap().get_raw_value("Path").unwrap()
}

#[test]
fn adding_twice_and_removing_restores_a_long_path_byte_for_byte() {
    let _sandbox = HkcuSandbox::new();
    let long = (0..1_000)
        .map(|index| format!(r"%USERPROFILE%\tools\{index}"))
        .collect::<Vec<_>>()
        .join(";");
    for vtype in [RegType::REG_EXPAND_SZ, RegType::REG_SZ] {
        let before = store(&long, vtype.clone());
        assert!(add(Path::new(DIR)).unwrap());
        assert!(!add(Path::new(DIR)).unwrap());
        assert_eq!(stored().vtype, vtype);
        assert_eq!(
            open().unwrap().get_value::<String, _>("Path").unwrap(),
            format!("{long};{DIR}")
        );
        assert!(remove(Path::new(DIR)).unwrap());
        assert!(!remove(Path::new(DIR)).unwrap());
        assert_eq!(stored().vtype, vtype);
        assert_eq!(stored().bytes, before);
    }
}

#[test]
fn a_user_without_a_path_gets_one_and_loses_it_again() {
    let _sandbox = HkcuSandbox::new();
    assert!(!remove(Path::new(DIR)).unwrap());
    assert!(add(Path::new(DIR)).unwrap());
    assert_eq!(stored().vtype, RegType::REG_EXPAND_SZ);
    assert!(remove(Path::new(DIR)).unwrap());
    assert!(open().unwrap().get_raw_value("Path").is_err());
}

#[test]
fn a_path_value_that_is_not_text_is_left_alone() {
    let _sandbox = HkcuSandbox::new();
    store(r"C:\a", RegType::REG_BINARY);
    let before = stored();
    assert!(add(Path::new(DIR)).is_err());
    assert!(remove(Path::new(DIR)).is_err());
    assert_eq!(stored().bytes, before.bytes);
}
