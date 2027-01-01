use crate::common::utf16::utf16;
use crate::common::write_file;
use iqleb_core::{convert, inspect_with, ConvertOptions, CsvOptions, InputEncoding, OutputFormat};

const GENUINE: [(&str, &str); 9] = [
    ("roman", "ⅠⅡⅢⅣⅤⅥ,ⅦⅧⅨⅩⅪⅫ\nⅫⅪⅩⅨⅧⅦ,ⅥⅤⅣⅢⅡⅠ\n"),
    ("circled", "①②③④⑤⑥,⑦⑧⑨⑩\n"),
    ("math", "≠≡≤≥≈∈∉∪,∩∧∨∴∵\n"),
    ("kana", "あいうえおかきくけこ,さしすせそ\n"),
    ("boxes", "╔═╗║╚╝╠╣╦╩╬\n═══════\n"),
    ("kana_one_cell", "えざばゅぞづぬぺんぼえは"),
    (
        "kana_with_one_circled_digit",
        "あいうえおかきくけこさしすせそたちつてと①なにぬねのはひふへほまみむめも\n",
    ),
    ("kana_lane_exactly_ninety_percent", "あいうえおかきくぼ①"),
    ("kana_table", "あい,うえ\nおか,きく\nけこ,さし\n"),
];

#[test]
fn genuine_utf16_of_ascii_looking_units_converts_when_declared() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in GENUINE {
        for (encoding, le) in [
            (InputEncoding::Utf16Le, true),
            (InputEncoding::Utf16Be, false),
        ] {
            let input = write_file(
                dir.path(),
                &format!("{name}_{le}.csv"),
                utf16(text, false, le),
            );
            let csv = CsvOptions {
                encoding: Some(encoding),
                ..CsvOptions::default()
            };
            let options = ConvertOptions {
                to: OutputFormat::Tsv,
                csv: csv.clone(),
                ..ConvertOptions::default()
            };
            let output = dir.path().join(format!("{name}_{le}.tsv"));
            convert(&input, &output, &options, |_| {})
                .unwrap_or_else(|e| panic!("convert {name} le={le}: {e}"));
            inspect_with(&input, None, &csv)
                .unwrap_or_else(|e| panic!("inspect {name} le={le}: {e}"));
        }
    }
}

#[test]
fn ascii_with_a_mostly_repeated_byte_lane_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let text = b"a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q;r;s;t;";
    for (name, bytes) in [
        ("le", text.to_vec()),
        ("be", [b"x".as_slice(), text].concat()),
    ] {
        let input = write_file(dir.path(), &format!("{name}.csv"), bytes);
        for encoding in [InputEncoding::Utf16Le, InputEncoding::Utf16Be] {
            let csv = CsvOptions {
                encoding: Some(encoding),
                ..CsvOptions::default()
            };
            let err = inspect_with(&input, None, &csv).unwrap_err();
            assert_eq!(err.kind(), "invalid-data", "{name}: {err}");
        }
    }
}
