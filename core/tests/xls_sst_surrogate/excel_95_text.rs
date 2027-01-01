use super::support::*;

fn convert_biff5(
    container: Container,
    codepage: u16,
    texts: &[&[u8]],
) -> Result<Vec<String>, String> {
    text_column(&container(&biff5_workbook(codepage, texts)))
}

#[test]
fn double_byte_excel_95_text_is_refused_naming_the_code_page() {
    for container in CONTAINERS {
        for codepage in [932, 936, 949, 950] {
            let error =
                convert_biff5(container, codepage, &[&[0xD6, 0xD0, 0xCE, 0xC4]]).unwrap_err();
            assert!(
                error.contains("unsupported-encoding") && error.contains(&codepage.to_string()),
                "code page {codepage}: {error}"
            );
        }
    }
}

#[test]
fn single_byte_excel_95_text_reads_in_its_code_page() {
    for container in CONTAINERS {
        let read = |codepage, text: &[u8]| convert_biff5(container, codepage, &[text]).unwrap();
        assert_eq!(
            read(1251, &[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]),
            ["Привет"]
        );
        assert_eq!(read(32768, &[0x63, 0x61, 0x66, 0x8E]), ["café"]);
        assert_eq!(read(32769, &[0x63, 0x61, 0x66, 0xE9]), ["café"]);
    }
}
