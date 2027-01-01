use iqleb_core::OutputFormat::{self, *};

use crate::common::edge_cases::{refused, run};

struct Text {
    name: &'static str,
    to: OutputFormat,
    sample: &'static str,
}

impl Text {
    fn settles(&self, bytes: &[u8]) {
        run(self.name, bytes, self.to);
    }

    fn the_unchanged_file_converts(&self) {
        let outcome = run(self.name, self.sample.as_bytes(), self.to);
        outcome.inspected.expect(self.name);
        outcome.converted.expect(self.name);
        assert!(!outcome.output.is_empty(), "{}", self.name);
    }

    fn every_truncation_returns_a_clean_result(&self) {
        for length in 0..self.sample.len() {
            self.settles(&self.sample.as_bytes()[..length]);
        }
    }

    fn encoding_traps_return_a_clean_result(&self) {
        let whole = self.sample.as_bytes();
        self.settles(&[b"\xEF\xBB\xBF", whole].concat());
        for order in [u16::to_le_bytes as fn(u16) -> [u8; 2], u16::to_be_bytes] {
            let wide: Vec<u8> = std::iter::once(0xFEFF)
                .chain(self.sample.encode_utf16())
                .flat_map(order)
                .collect();
            self.settles(&wide);
            self.settles(&wide[..wide.len() - 1]);
        }
        for bad in [0x00, 0x80, 0xC0, 0xFF] {
            for at in [0, whole.len() / 2, whole.len()] {
                let mut bytes = whole.to_vec();
                bytes.insert(at, bad);
                self.settles(&bytes);
            }
        }
        self.settles(self.sample.replace('\n', "\r\n").as_bytes());
        self.settles(self.sample.replace('\n', "\r").as_bytes());
    }

    fn blank_and_binary_content_returns_a_clean_result(&self) {
        let hostile: [&[u8]; 9] = [
            b"",
            b"x",
            b"\0",
            b"\n\n\n\n",
            b"   \t  ",
            b"\xFF\xFE",
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
            &[0x00; 2048],
            &[0xFF; 2048],
        ];
        for bytes in hostile {
            self.settles(bytes);
        }
    }

    fn a_very_long_line_returns_a_clean_result(&self) {
        let long = "a".repeat(200_000);
        self.settles(long.as_bytes());
        self.settles(self.sample.replace("alice", &long).as_bytes());
    }
}

macro_rules! formats {
    ($($format:ident: $case:expr;)+) => {
        $(mod $format {
            use super::*;

            const CASE: Text = $case;

            #[test]
            fn the_unchanged_file_converts() {
                CASE.the_unchanged_file_converts();
            }

            #[test]
            fn every_truncation_returns_a_clean_result() {
                CASE.every_truncation_returns_a_clean_result();
            }

            #[test]
            fn encoding_traps_return_a_clean_result() {
                CASE.encoding_traps_return_a_clean_result();
            }

            #[test]
            fn blank_and_binary_content_returns_a_clean_result() {
                CASE.blank_and_binary_content_returns_a_clean_result();
            }

            #[test]
            fn a_very_long_line_returns_a_clean_result() {
                CASE.a_very_long_line_returns_a_clean_result();
            }
        })+
    };
}

formats! {
    asciidoc: Text { name: "case.adoc", to: Markdown, sample: "= Title\n\nalice and bob.\n" };
    csv: Text { name: "case.csv", to: Json, sample: "id,name\n1,alice\n2,bob\n" };
    eml: Text {
        name: "case.eml",
        to: Markdown,
        sample: "From: a@example.com\nSubject: hi\nContent-Type: text/plain\n\nalice\n",
    };
    fb2: Text {
        name: "case.fb2",
        to: Markdown,
        sample: r#"<?xml version="1.0"?><FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0"><description><title-info><book-title>t</book-title></title-info></description><body><section><p>alice</p></section></body></FictionBook>"#,
    };
    html: Text {
        name: "case.html",
        to: Markdown,
        sample: "<!doctype html>\n<html><body>\n<p>alice</p>\n</body></html>\n",
    };
    ipynb: Text {
        name: "case.ipynb",
        to: Markdown,
        sample: r##"{"cells":[{"cell_type":"markdown","metadata":{},"source":["alice"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"##,
    };
    json: Text {
        name: "case.json",
        to: Csv,
        sample: r#"[{"id":1,"name":"alice"},{"id":2,"name":"bob"}]"#,
    };
    jsonl: Text {
        name: "case.jsonl",
        to: Csv,
        sample: "{\"id\":1,\"name\":\"alice\"}\n{\"id\":2,\"name\":\"bob\"}\n",
    };
    markdown: Text {
        name: "case.md",
        to: PlainText,
        sample: "# Title\n\nalice and *bob*.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
    };
    mbox: Text {
        name: "case.mbox",
        to: Markdown,
        sample: "From a@example.com Thu Jan  1 00:00:00 1970\nFrom: a@example.com\nSubject: hi\n\nalice\n",
    };
    microdvd: Text { name: "case.sub", to: Srt, sample: "{1}{1}25\n{25}{50}alice\n" };
    psv: Text { name: "case.psv", to: Json, sample: "id|name\n1|alice\n2|bob\n" };
    rst: Text { name: "case.rst", to: Markdown, sample: "Title\n=====\n\nalice and bob.\n" };
    rtf: Text { name: "case.rtf", to: Markdown, sample: r#"{\rtf1\ansi alice\par }"# };
    sbv: Text { name: "case.sbv", to: Srt, sample: "0:00:01.000,0:00:02.000\nalice\n" };
    svg: Text {
        name: "case.svg",
        to: Png,
        sample: r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="4" height="4"/></svg>"#,
    };
    tsv: Text { name: "case.tsv", to: Json, sample: "id\tname\n1\talice\n2\tbob\n" };
    ttml: Text {
        name: "case.ttml",
        to: Srt,
        sample: r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="00:00:01.000" end="00:00:02.000">alice</p></div></body></tt>"#,
    };
    txt: Text { name: "case.txt", to: Json, sample: "id;name\n1;alice\n2;bob\n" };
}

fn settle(name: &str, to: OutputFormat, contents: &[&str]) {
    for content in contents {
        run(name, content.as_bytes(), to);
    }
}

fn refuse(name: &str, to: OutputFormat, contents: &[&str]) {
    for content in contents {
        refused(name, content.as_bytes(), to);
    }
}

fn settle_repeated(name: &str, to: OutputFormat, marks: &[&str]) {
    for mark in marks {
        run(name, mark.repeat(5_000).as_bytes(), to);
    }
}

#[test]
fn ragged_quoted_and_duplicate_csv_rows_return_a_clean_result() {
    settle(
        "case.csv",
        Json,
        &[
            "a,a,a\n1,2,3\n",
            ",,,\n,,,\n",
            "a,b\n1\n1,2,3\n",
            "a,b\n\"1,2\n",
            "a,b\n1\"2,3\n",
            "n\nNaN\ninf\n-inf\n1e999\n9223372036854775808\n",
        ],
    );
    settle_repeated("case.csv", Json, &["a,"]);
}

#[test]
fn ragged_and_duplicate_tsv_rows_return_a_clean_result() {
    settle(
        "case.tsv",
        Json,
        &[
            "a\ta\ta\n1\t2\t3\n",
            "\t\t\t\n\t\t\t\n",
            "a\tb\n1\n1\t2\t3\n",
            "a\tb\n\"1\t2\n",
            "n\nNaN\ninf\n1e999\n9223372036854775808\n",
        ],
    );
    settle_repeated("case.tsv", Json, &["a\t"]);
}

#[test]
fn unclosed_and_deeply_nested_html_returns_a_clean_result() {
    settle_repeated(
        "case.html",
        Markdown,
        &[
            "<div>",
            "<ul><li>",
            "<table><tr><td>",
            "<b>",
            "</p>",
            "<",
            "&",
        ],
    );
    settle(
        "case.html",
        Markdown,
        &[
            "<!-- never closed",
            "<p title=\"never closed",
            "<p>&#4294967295;&#x110000;&#0;&#xD800;</p>",
        ],
    );
}

#[test]
fn unclosed_and_deeply_nested_markdown_returns_a_clean_result() {
    settle_repeated(
        "case.md",
        PlainText,
        &["> ", "- ", "[", "*", "_", "`", "![", "<div>", "|"],
    );
    settle(
        "case.md",
        PlainText,
        &["```\nnever closed\n", "<!-- never closed\n"],
    );
}

#[test]
fn deeply_nested_json_returns_a_clean_result() {
    for name in ["case.json", "case.jsonl"] {
        for depth in [64, 1_000, 100_000] {
            let arrays = format!("[{{\"a\":{}{}}}]", "[".repeat(depth), "]".repeat(depth));
            settle(
                name,
                Csv,
                &[
                    "[".repeat(depth).as_str(),
                    "{\"a\":".repeat(depth).as_str(),
                    &arrays,
                ],
            );
        }
    }
}

#[test]
fn broken_json_is_refused() {
    refuse(
        "case.json",
        Csv,
        &[
            "",
            "[",
            "[{",
            "[{\"a\":1},",
            "[{\"a\":NaN}]",
            "[{\"a\":Infinity}]",
            "[{\"a\":1}] trailing",
            "[{\"a\":\"\\ud800\"}]",
            "{]",
        ],
    );
}

#[test]
fn broken_json_lines_are_refused() {
    refuse(
        "case.jsonl",
        Csv,
        &[
            "{",
            "{\"a\":1}\n{\"a\":\n",
            "{\"a\":NaN}\n",
            "{\"a\":1} trailing\n",
            "{]\n",
        ],
    );
}

#[test]
fn duplicate_keys_and_huge_json_numbers_return_a_clean_result() {
    settle(
        "case.json",
        Csv,
        &[
            "[{\"a\":1,\"a\":2}]",
            "[{\"a\":1e999}]",
            "[{\"a\":18446744073709551616}]",
            "[{\"\":null},{}]",
        ],
    );
}

#[test]
fn broken_mime_structures_return_a_clean_result() {
    for (headers, body) in [
        ("Content-Type: multipart/mixed", "no boundary"),
        ("Content-Type: multipart/mixed; boundary=\"\"", "--\n"),
        (
            "Content-Type: multipart/mixed; boundary=b",
            "--b\n\nnever closed",
        ),
        ("Content-Type: text/plain; charset=nonsense", "alice"),
        ("Content-Transfer-Encoding: base64", "!!!not base64!!!"),
        ("Content-Transfer-Encoding: quoted-printable", "=ZZ=\n="),
        ("Subject: =?utf-8?B?!!!?=\nSubject: again", "alice"),
    ] {
        let message = format!("From: a@example.com\n{headers}\n\n{body}\n");
        run("case.eml", message.as_bytes(), Markdown);
    }
}

#[test]
fn deeply_nested_mail_parts_return_a_clean_result() {
    let mut body = String::new();
    for level in 0..500 {
        body.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=b{level}\n\n--b{level}\n"
        ));
    }
    run("case.eml", body.as_bytes(), Markdown);
}
