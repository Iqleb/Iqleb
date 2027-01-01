use std::path::Path;

use super::encoding_guess::{
    detected_encoding, encoding_choices, guess, guessed_encoding, text_encoding, SAMPLE_BYTES,
};
use crate::format::{CodePage, CsvOptions, InputEncoding, InputFormat};

const WINDOWS_1256: Option<InputEncoding> = Some(InputEncoding::CodePage(CodePage::Windows1256));
const WINDOWS_1252: Option<InputEncoding> = Some(InputEncoding::Windows1252);

fn guessed(bytes: &[u8]) -> Option<InputEncoding> {
    guess(bytes, Path::new("export.csv"))
}

fn padded(prefix_len: usize, tail: &[u8]) -> Vec<u8> {
    let mut bytes = b"id\n".to_vec();
    bytes.resize(prefix_len, b'a');
    bytes.extend_from_slice(tail);
    bytes
}

fn guessed_from_file(bytes: &[u8], name: &str) -> Option<InputEncoding> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    guessed_encoding(&path)
}

#[test]
fn accented_letters_inside_ascii_words_read_as_windows_1252() {
    assert_eq!(
        guessed(b"name,city\nJos\xE9,Z\xFCrich\nS\xE3o,Paulo\n"),
        WINDOWS_1252
    );
}

#[test]
fn arabic_words_with_the_article_read_as_windows_1256() {
    assert_eq!(
        guessed(b"id,\xC7\xE1\xC7\xD3\xE3\n1,\xE3\xCD\xE3\xCF \xC7\xE1\xDA\xE1\xED\n"),
        WINDOWS_1256
    );
}

#[test]
fn arabic_words_without_the_article_are_not_guessed() {
    assert_eq!(
        guessed(b"id,name\n1,\xE3\xCD\xE3\xCF\n2,\xD3\xDA\xED\xCF\n"),
        None
    );
    assert_eq!(guessed(b"id,name\n1,\xE3\xCD\xE3\xCF\n"), None);
}

#[test]
fn an_arabic_run_of_two_bytes_counts_and_one_byte_does_not() {
    assert_eq!(guessed(b"id\n\xC7\xE1\n"), WINDOWS_1256);
    assert_eq!(guessed(b"id\n\xC7\n"), None);
}

#[test]
fn a_foreign_run_of_two_bytes_refuses_and_one_byte_is_neutral() {
    assert_eq!(guessed(b"name,price\nJos\xE9,\xA3\xA3\n"), None);
    assert_eq!(guessed(b"name,price\nJos\xE9,\xA3\n"), WINDOWS_1252);
}

#[test]
fn a_symbol_inside_a_word_refuses_and_beside_one_letter_is_neutral() {
    assert_eq!(guessed(b"name,t\nJos\xE9,z\xB3oty\n"), None);
    assert_eq!(guessed(b"name,t\nJos\xE9,25\xB0C\n"), WINDOWS_1252);
}

#[test]
fn cyrillic_greek_and_hebrew_are_not_guessed() {
    for bytes in [
        &b"id\n\xC8\xE2\xE0\xED \xCF\xE5\xF2\xF0\xEE\xE2\n"[..],
        b"id\n\xC8\xC2\xC0\xCD\xCE\xC2\n",
        b"id\n\xE1\xE8\xE9\xE0\xEC \xF9\xEC\xE5\xED\n",
        b"id\n\xC1\xC8\xC7\xD1\xC1\n",
    ] {
        assert_eq!(guessed(bytes), None, "{bytes:?}");
    }
}

#[test]
fn turkish_letters_read_as_eth_y_acute_or_thorn_are_not_latin() {
    assert_eq!(guessed(b"city\nKay\xFDseri\n"), None);
    assert_eq!(guessed(b"city\n\xDEi\xFEli\n"), None);
}

#[test]
fn latin_and_arabic_words_together_are_not_guessed() {
    assert_eq!(guessed(b"a,b\nJos\xE9,\xC7\xE1\xC7\xD3\xE3\n"), None);
}

#[test]
fn a_byte_windows_1252_leaves_undefined_is_not_read_as_windows_1252() {
    assert_eq!(guessed(b"name,x\nJos\xE9,\x81\n"), None);
}

#[test]
fn utf8_text_and_marked_files_are_never_guessed() {
    assert_eq!(guessed("name\nJosé,محمد\n".as_bytes()), None);
    assert_eq!(guessed(b"\xEF\xBB\xBFname\nJos\xE9\n"), None);
    assert_eq!(
        guessed(b"\xFF\xFEn\x00a\x00m\x00e\x00\n\x00J\x00\xE9\x00"),
        None
    );
    assert_eq!(guessed(b"plain,ascii\n1,2\n"), None);
}

#[test]
fn the_last_byte_of_the_sample_counts_and_the_next_does_not() {
    let inside = padded(SAMPLE_BYTES - 5, b"Jos\xE9,");
    assert_eq!(inside[SAMPLE_BYTES - 2], 0xE9);
    assert_eq!(guessed_from_file(&inside, "export.csv"), WINDOWS_1252);
    let outside = padded(SAMPLE_BYTES - 3, b"Jos\xE9,");
    assert_eq!(outside[SAMPLE_BYTES], 0xE9);
    assert_eq!(guessed_from_file(&outside, "export.csv"), None);
}

#[test]
fn a_character_cut_at_the_end_of_the_sample_or_the_file_is_not_guessed() {
    let short = padded(SAMPLE_BYTES - 5, b"Jos\xE9");
    assert_eq!(short.len(), SAMPLE_BYTES - 1);
    assert_eq!(guessed(&short), None);
    let full = padded(SAMPLE_BYTES - 4, b"Jos\xE9");
    assert_eq!(full.len(), SAMPLE_BYTES);
    assert_eq!(guessed(&full), None);
    assert_eq!(guessed(b"id,name\n1,Jos\xC3"), None);
    assert_eq!(guessed(b"id,name\n1,Jos\xE9,\xC3"), WINDOWS_1252);
}

#[test]
fn a_run_cut_by_the_end_of_a_full_sample_is_left_out() {
    let mut bytes = padded(SAMPLE_BYTES - 7, b"Jos\xE9,\xA3\xA3");
    bytes.extend_from_slice(b"\xA3\n");
    assert_eq!(guessed_from_file(&bytes, "export.csv"), WINDOWS_1252);
}

#[test]
fn a_compressed_name_is_not_guessed() {
    assert_eq!(guessed_from_file(b"name\nJos\xE9\n", "export.csv.gz"), None);
    assert_eq!(
        guessed_from_file(b"name\nJos\xE9\n", "export.csv"),
        WINDOWS_1252
    );
}

#[test]
fn a_missing_file_is_not_guessed() {
    assert_eq!(
        guessed_encoding(Path::new("/nonexistent/iqleb/export.csv")),
        None
    );
}

#[test]
fn a_persian_word_with_a_zero_width_non_joiner_is_not_guessed() {
    assert_eq!(
        guessed(b"id\n\xC7\xE1\xC7\n\xE3\xED\x9D\xD4\xE6\xCF\n"),
        None
    );
}

#[test]
fn czech_text_without_y_acute_reads_as_windows_1252() {
    assert_eq!(guessed(b"name\nDvo\xF8\xE1k\n"), WINDOWS_1252);
}

#[test]
fn only_a_caller_that_sets_detect_encoding_gets_the_guess() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.csv");
    std::fs::write(&path, b"name\nJos\xE9\n").unwrap();
    let default = crate::format::CsvOptions::default();
    assert_eq!(default.input_encoding(&path), None);
    let detecting = crate::format::CsvOptions {
        detect_encoding: true,
        ..default.clone()
    };
    assert_eq!(detecting.input_encoding(&path), WINDOWS_1252);
    let declared = crate::format::CsvOptions {
        encoding: Some(InputEncoding::Utf8),
        ..detecting
    };
    assert_eq!(declared.input_encoding(&path), Some(InputEncoding::Utf8));
}

#[test]
fn nul_patterned_utf16_or_utf32_holding_the_article_bytes_is_not_guessed() {
    let mut utf16 = b"i\0d\0\n\0\xC7\xE1\n\0".to_vec();
    utf16.extend(b"a\0,\0b\0\n\0".repeat(20));
    assert_eq!(guessed(&utf16), None);
    let mut utf32 = b"i\0\0\0d\0\0\0\n\0\0\0\xC7\xE1\0\0\n\0\0\0".to_vec();
    utf32.extend(b"a\0\0\0,\0\0\0b\0\0\0\n\0\0\0".repeat(20));
    assert_eq!(guessed(&utf32), None);
}

#[test]
fn a_binary_or_compressed_signature_before_latin_text_is_not_guessed() {
    assert_eq!(guessed(b"SQLite format 3\0name\nJos\xE9\n"), None);
    assert_eq!(guessed(b"\x1F\x8B\x08\0name\nJos\xE9\n"), None);
    assert_eq!(guessed(b"SQLite format 2\nname\nJos\xE9\n"), WINDOWS_1252);
}

#[test]
fn a_run_starting_with_0x80_is_a_run() {
    assert_eq!(guessed(b"name,p\nJos\xE9,\x80\x80\n"), None);
    assert_eq!(guessed(b"name,p\nJos\xE9,\x80\n"), WINDOWS_1252);
}

#[test]
fn a_lone_arabic_letter_byte_beside_latin_words_is_neutral() {
    assert_eq!(guessed(b"name,c\nJos\xE9,\xC7\n"), WINDOWS_1252);
}

#[test]
fn eth_and_capital_thorn_beside_a_letter_are_not_latin() {
    assert_eq!(guessed(b"city\nda\xF0\n"), None);
    assert_eq!(guessed(b"city\n\xDEile\n"), None);
    assert_eq!(guessed(b"city\nda\xE7\n"), WINDOWS_1252);
}

#[test]
fn valid_utf8_cut_at_the_end_of_a_full_sample_is_not_guessed_even_when_it_reads_as_latin() {
    let full = padded(SAMPLE_BYTES - 5, b"a\xC5\x8A,\xC3");
    assert_eq!(full.len(), SAMPLE_BYTES);
    assert_eq!(guessed(&full), None);
    assert_eq!(guessed("name\naŊ\n".as_bytes()), None);
}

#[test]
fn a_0x80_byte_at_the_cut_is_left_out_with_its_run() {
    let mut bytes = padded(SAMPLE_BYTES - 7, b"Jos\xE9,\xA3\x80");
    assert_eq!(bytes.len(), SAMPLE_BYTES);
    bytes.extend_from_slice(b"\n");
    assert_eq!(guessed_from_file(&bytes, "export.csv"), WINDOWS_1252);
}

#[test]
fn persian_letters_and_tashkeel_count_as_arabic_letters() {
    for bytes in [
        &b"id\n\xC7\xE1\x81\xD1\x90\xC7\xD1\n"[..],
        b"id\n\xC7\xE1\xDA\xF3\xD1\xF3\xC8\xED\xF8\xC9\n",
        b"id\n\xC7\xE1\xE3\xCF\xED\xC9 \xD3\xFF\n",
    ] {
        assert_eq!(guessed(bytes), WINDOWS_1256, "{bytes:?}");
    }
}

#[test]
fn caption_and_plain_text_formats_are_guessed_and_ttml_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes");
    std::fs::write(&path, b"1\nJos\xE9\n").unwrap();
    let detecting = CsvOptions {
        detect_encoding: true,
        ..CsvOptions::default()
    };
    for format in [
        InputFormat::PlainText,
        InputFormat::Srt,
        InputFormat::Vtt,
        InputFormat::Lrc,
        InputFormat::Sbv,
        InputFormat::MicroDvd,
        InputFormat::Ass,
        InputFormat::Ssa,
        InputFormat::Csv,
        InputFormat::Txt,
    ] {
        assert_eq!(
            detected_encoding(&path, format, &detecting),
            WINDOWS_1252,
            "{format:?}"
        );
        assert_eq!(
            text_encoding(&path, format, &detecting),
            WINDOWS_1252,
            "{format:?}"
        );
        assert_eq!(
            text_encoding(&path, format, &CsvOptions::default()),
            None,
            "{format:?}"
        );
    }
    for format in [InputFormat::Ttml, InputFormat::Markdown, InputFormat::Json] {
        assert_eq!(
            detected_encoding(&path, format, &detecting),
            None,
            "{format:?}"
        );
        assert_eq!(text_encoding(&path, format, &detecting), None, "{format:?}");
    }
}

#[test]
fn a_declared_encoding_wins_over_the_guess_for_captions_and_ttml() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes");
    std::fs::write(&path, b"1\nJos\xE9\n").unwrap();
    let declared = CsvOptions {
        detect_encoding: true,
        encoding: WINDOWS_1256,
        ..CsvOptions::default()
    };
    for format in [InputFormat::Srt, InputFormat::PlainText, InputFormat::Ttml] {
        assert_eq!(
            text_encoding(&path, format, &declared),
            WINDOWS_1256,
            "{format:?}"
        );
        assert_eq!(
            detected_encoding(&path, format, &declared),
            None,
            "{format:?}"
        );
    }
}

fn choices(bytes: &[u8]) -> Option<[(String, String); 2]> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.csv");
    std::fs::write(&path, bytes).unwrap();
    let detecting = CsvOptions {
        detect_encoding: true,
        ..CsvOptions::default()
    };
    encoding_choices(&path, InputFormat::Csv, &detecting)
        .map(|both| both.map(|choice| (choice.encoding.to_string(), choice.line)))
}

fn pair(west: &str, east: &str) -> Option<[(String, String); 2]> {
    Some([
        ("Windows-1252".to_owned(), west.to_owned()),
        ("Windows-1250".to_owned(), east.to_owned()),
    ])
}

#[test]
fn letters_that_fit_two_code_pages_show_their_first_line_read_both_ways() {
    assert_eq!(
        choices(b"id,n\xE9v\n1,Gy\xF5r\r\n2,Sz\xFBcs\n"),
        pair("1,Gyõr", "1,Győr")
    );
    assert_eq!(choices(b"Dvo\xF8\xE1k"), pair("Dvoøák", "Dvořák"));
}

#[test]
fn letters_both_code_pages_read_alike_offer_no_choice() {
    assert_eq!(choices(b"name,city\nJos\xE9,Z\xFCrich\n"), None);
    assert_eq!(choices(b"name,price\nJos\xE9,\xA3\n"), None);
    assert_eq!(choices(b"name\nLou\xFFs\n"), None);
}

#[test]
fn a_byte_windows_1250_leaves_undefined_offers_no_choice() {
    assert_eq!(guessed(b"name,x\nGy\xF5r,\x88\n"), WINDOWS_1252);
    assert_eq!(choices(b"name,x\nGy\xF5r,\x88\n"), None);
}

#[test]
fn arabic_utf8_and_declared_files_offer_no_choice() {
    assert_eq!(choices(b"id\n\xC7\xE1\xC7\xD3\xE3\n"), None);
    assert_eq!(choices("id\nGyőr\n".as_bytes()), None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.csv");
    std::fs::write(&path, b"id\nGy\xF5r\n").unwrap();
    let declared = CsvOptions {
        detect_encoding: true,
        encoding: WINDOWS_1252,
        ..CsvOptions::default()
    };
    assert_eq!(encoding_choices(&path, InputFormat::Csv, &declared), None);
}

#[test]
fn a_long_line_is_cut_around_its_first_differing_letter() {
    let mut bytes = vec![b'a'; 100];
    bytes.push(0xF5);
    bytes.resize(300, b'b');
    let [(_, west), (_, east)] = choices(&bytes).unwrap();
    assert_eq!(west, format!("{}õ{}", "a".repeat(30), "b".repeat(49)));
    assert_eq!(east, format!("{}ő{}", "a".repeat(30), "b".repeat(49)));
}

#[test]
fn a_run_cut_by_the_end_of_a_full_sample_offers_no_choice() {
    let mut bytes = padded(SAMPLE_BYTES - 7, b"Jos\xE9,a\xF5");
    assert_eq!(bytes.len(), SAMPLE_BYTES);
    bytes.extend_from_slice(b"\n");
    assert_eq!(choices(&bytes), None);
}

#[test]
fn a_symbol_before_a_letter_that_windows_1250_reads_as_a_letter_offers_the_choice() {
    for (bytes, west, east) in [
        (
            &b"name,city\n\xA3ukasz,Krak\xF3w\n"[..],
            "£ukasz,Kraków",
            "Łukasz,Kraków",
        ),
        (b"\xBCubica,Krak\xF3w\n", "¼ubica,Kraków", "Ľubica,Kraków"),
    ] {
        assert_eq!(guessed(bytes), WINDOWS_1252);
        assert_eq!(
            choices(bytes),
            Some([
                ("Windows-1252".to_owned(), west.to_owned()),
                ("Windows-1250".to_owned(), east.to_owned()),
            ])
        );
    }
}

#[test]
fn a_symbol_of_western_text_offers_no_choice() {
    for bytes in [
        &b"caf\xE9,\xA35\n"[..],
        b"caf\xE9,5 m\xB3\n",
        b"caf\xE9,\xBFC\xF3mo?\n",
        b"caf\xE9,\xA1Hola!\n",
        b"caf\xE9,\xA9Acme\n",
    ] {
        assert_eq!(guessed(bytes), WINDOWS_1252);
        assert_eq!(choices(bytes), None, "{bytes:?}");
    }
}

#[test]
fn shift_jis_katakana_beside_ascii_bytes_is_not_guessed() {
    assert_eq!(guessed(b"name,n\n\x83h\x83C\x83c,1\n"), None);
    assert_eq!(guessed(b"name\nch\x83teau\n"), None);
}

#[test]
fn a_mac_roman_e_acute_after_a_lower_case_letter_is_not_guessed() {
    assert_eq!(guessed(b"name\nJos\x8E\n"), None);
    assert_eq!(guessed(b"name\nR\x8Esum\x8E\n"), None);
}

#[test]
fn a_florin_sign_and_a_capital_z_caron_in_western_text_still_read_as_windows_1252() {
    for bytes in [
        &b"name,c\nJos\xE9,\x8Ei\x9Eek\n"[..],
        b"name,p\nJos\xE9,\x8325\n",
        b"name\nKO\x8EA\n\x8EI\x8EEK\n",
    ] {
        assert_eq!(guessed(bytes), WINDOWS_1252, "{bytes:?}");
    }
}
