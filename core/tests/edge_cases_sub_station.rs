use iqleb_core::OutputFormat;

use crate::edge_cases_srt::Captions;

macro_rules! sub_station {
    ($format:ident, $name:literal, $field:literal, $prefix:literal, $document:literal) => {
        mod $format {
            use super::*;

            const DOCUMENT: &str = $document;

            const CASE: Captions = Captions {
                name: $name,
                to: OutputFormat::Srt,
            };

            fn with_events(events: &str) -> String {
                format!("[Events]\n{events}\n")
            }

            #[test]
            fn an_empty_file_is_refused() {
                assert_eq!(CASE.refused_kind(b"").0, "empty-input");
            }

            #[test]
            fn every_truncation_is_refused_or_reads_at_most_one_cue() {
                CASE.every_cut_reads_at_most_one_cue(DOCUMENT);
            }

            #[test]
            fn a_file_without_an_events_section_is_refused() {
                let hostile: [&[u8]; 6] = [
                    b"x",
                    b"\n\r\n\r",
                    b"[Script Info]\n",
                    b"[Events",
                    b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
                    b"PK\x03\x04\x14\x00\x00\x00",
                ];
                for bytes in hostile {
                    assert_eq!(CASE.refused_kind(bytes).0, "invalid-data");
                }
            }

            #[test]
            fn damaged_format_lines_are_refused() {
                let many = vec!["x"; 1024].join(",");
                for format in [
                    "",
                    ",",
                    "Start",
                    "Start, End",
                    "Text, Start, End",
                    "Start, Start, End, Text",
                    "Start, , End, Text",
                    many.as_str(),
                ] {
                    let text = with_events(&format!("Format: {format}"));
                    assert_eq!(CASE.refused_kind(text.as_bytes()).0, "invalid-data", "{format}");
                }
            }

            #[test]
            fn damaged_events_are_refused() {
                let format = "Format: Start, End, Text\n";
                let hostile = [
                    "Dialogue: 0:00:01.00,0:00:02.00,x".to_owned(),
                    format!("{format}Dialogue:"),
                    format!("{format}Dialogue: 0:00:01.00"),
                    format!("{format}Dialogue: 0:00:01.00,0:00:02.00"),
                    format!("{format}Dialogue: NaN,0:00:02.00,x"),
                    format!("{format}Dialogue: -0:00:01.00,0:00:02.00,x"),
                    format!("{format}Dialogue: 4294967295:00:00.00,0:00:02.00,x"),
                    format!("{format}Dialogue: 0:99:00.00,0:00:02.00,x"),
                    format!("{format}Comment: inf,0:00:02.00,x"),
                ];
                for events in hostile {
                    assert_eq!(
                        CASE.refused_kind(with_events(&events).as_bytes()).0,
                        "invalid-data",
                        "{events}"
                    );
                }
            }

            #[test]
            fn an_overlong_override_block_is_refused() {
                let block = format!("{{\\b1{}}}Hello", "x".repeat(1 << 16));
                let text = DOCUMENT.replace("Hello", &block);
                assert_eq!(CASE.refused_kind(text.as_bytes()).0, "invalid-data");
            }

            #[test]
            fn too_many_sections_are_refused() {
                let text = format!("{DOCUMENT}{}", "[Fonts]\n".repeat(1024));
                assert_eq!(CASE.refused_kind(text.as_bytes()).0, "invalid-data");
            }

            #[test]
            fn repeated_sections_and_extreme_layers_or_marks_are_read() {
                let text = format!(
                    "{DOCUMENT}[Events]\nFormat: {}, Start, End, Text\nDialogue: {}9223372036854775808,0:00:03.00,0:00:04.00,x\n",
                    $field, $prefix
                );
                assert_eq!(CASE.cues(text.as_bytes()), 2);
            }

            #[test]
            fn unbalanced_and_deeply_nested_overrides_are_read_without_a_panic() {
                let nested = format!("{{\\t({}{})}}x", "\\t(".repeat(256), ")".repeat(256));
                for tail in [
                    "{",
                    "}",
                    "{\\",
                    "{\\t(",
                    "{\\p1}m 0 0",
                    "\\",
                    nested.as_str(),
                ] {
                    let text = format!("{}{tail}\n", DOCUMENT.trim_end());
                    assert!(CASE.cues(text.as_bytes()) <= 1, "{tail}");
                }
            }

            #[test]
            fn byte_order_marks_and_every_line_ending_read_one_cue() {
                for ending in ["\n", "\r\n", "\r"] {
                    assert_eq!(
                        CASE.cues(DOCUMENT.replace('\n', ending).as_bytes()),
                        1,
                        "{ending:?}"
                    );
                }
                let mut utf8 = vec![0xEF, 0xBB, 0xBF];
                utf8.extend_from_slice(DOCUMENT.as_bytes());
                assert_eq!(CASE.cues(&utf8), 1);
                let mut little = vec![0xFF, 0xFE];
                little.extend(DOCUMENT.encode_utf16().flat_map(u16::to_le_bytes));
                assert_eq!(CASE.cues(&little), 1);
                little.pop();
                assert_eq!(CASE.refused_kind(&little).0, "invalid-data");
            }

            #[test]
            fn invalid_utf8_is_refused_and_an_embedded_nul_is_text() {
                let mut bytes = DOCUMENT.as_bytes().to_vec();
                bytes.extend_from_slice(b"\xc0\xaf\n");
                assert_eq!(CASE.refused_kind(&bytes).0, "invalid-data");
                assert_eq!(CASE.cues(DOCUMENT.replace("Hello", "a\0b").as_bytes()), 1);
            }

            #[test]
            fn a_very_long_text_field_is_read() {
                let long = "a".repeat(1 << 16);
                assert_eq!(CASE.cues(DOCUMENT.replace("Hello", &long).as_bytes()), 1);
            }
        }
    };
}

sub_station!(ass, "case.ass", "Layer", "", "[Script Info]\nScriptType: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,Hello\n");
sub_station!(ssa, "case.ssa", "Marked", "Marked=", "[Script Info]\nScriptType: v4.00\n\n[Events]\nFormat: Marked, Start, End, Style, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,Hello\n");
