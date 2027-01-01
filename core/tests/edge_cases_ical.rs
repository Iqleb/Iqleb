use crate::edge_cases_geojson::Source;

pub(super) const ICAL: Source = Source {
    name: "case.ics",
    whole: "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:x\nEND:VEVENT\nEND:VCALENDAR\n",
};
pub(super) const VCARD: Source = Source {
    name: "case.vcf",
    whole: "BEGIN:VCARD\nVERSION:3.0\nFN:x\nEND:VCARD\n",
};
const SOURCES: [(Source, &str, &str); 2] = [(ICAL, "VCALENDAR", "SUMMARY"), (VCARD, "VCARD", "FN")];

#[test]
fn byte_order_marks_and_lf_or_crlf_read_one_row() {
    for (source, _, _) in SOURCES {
        source.reads_one_row(format!("\u{feff}{}", source.whole));
        source.reads_one_row(source.whole.replace('\n', "\r\n"));
    }
}

#[test]
fn utf16_and_lone_carriage_returns_return_a_clean_result() {
    for (source, _, _) in SOURCES {
        for bytes in source.utf16() {
            source.settles(bytes);
        }
        source.settles_with("\n", "\r");
    }
}

#[test]
fn unbalanced_and_misplaced_blocks_are_refused() {
    for (source, block, property) in SOURCES {
        for text in [
            format!("END:{block}\n"),
            format!("BEGIN:{block}\n"),
            "BEGIN:OTHER\nEND:OTHER\n".to_owned(),
            format!("BEGIN:{block}\nEND:OTHER\n"),
            format!("{property}:x\nBEGIN:{block}\nEND:{block}\n"),
            format!("BEGIN:{block}\nno colon here\nEND:{block}\n"),
        ] {
            source.refuses(text);
        }
    }
}

#[test]
fn deeply_nested_blocks_are_refused() {
    for (source, block, _) in SOURCES {
        let begins = format!("BEGIN:{block}\n").repeat(64);
        let ends = format!("END:{block}\n").repeat(64);
        source.refuses(begins + &ends);
    }
}

#[test]
fn an_overlong_property_is_refused() {
    let long = "a".repeat(9 << 20);
    for (source, _, property) in SOURCES {
        source.refuses_with(&format!("{property}:x"), &format!("{property}:{long}"));
    }
}

#[test]
fn damaged_encodings_and_parameters_return_a_clean_result() {
    for (source, _, property) in SOURCES {
        let line = format!("{property}:x");
        for tail in [
            ";ENCODING=QUOTED-PRINTABLE:=",
            ";ENCODING=QUOTED-PRINTABLE:=4",
            ";ENCODING=QUOTED-PRINTABLE:=ZZ=+F=",
            ";CHARSET=nonsense:x",
            ";CHARSET=ISO-8859-999:x",
            ";TZID=\"unclosed:x",
            ";;;;=;=:x",
            ":\0\\",
        ] {
            source.settles_with(&line, &format!("{property}{tail}"));
        }
        source.settles_with(&line, ":x");
        source.settles(source.with_byte(source.whole.find(&line).unwrap() + 5, 0xC3));
    }
}

#[test]
fn repeated_properties_keep_one_row() {
    for (source, _, property) in SOURCES {
        let line = format!("{property}:x\n");
        source.reads_one_row(source.whole.replace(&line, &line.repeat(4096)));
    }
}

#[test]
fn damaged_date_values_are_kept_as_text_without_a_panic() {
    for value in [
        "",
        "2",
        "20260101T",
        "20260101T000000é",
        "20260101T00000é",
        "é0260101",
        "99999999T999999Z",
        "20260101X000000",
    ] {
        let line = format!("SUMMARY:x\nDTSTART:{value}");
        ICAL.reads_one_row(ICAL.whole.replace("SUMMARY:x", &line));
    }
}
