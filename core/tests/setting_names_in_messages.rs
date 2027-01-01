use std::fs;
use std::path::{Path, PathBuf};

const MARK: &str = "on the command line)";
const LISTED_ON_ISSUE_6744: [(&str, &str); 6] = [
    ("core/src/read/csv/errors.rs", "Pass --delimiter with a"),
    (
        "core/src/read/dbf/pages.rs",
        "name the encoding with --input-encoding",
    ),
    (
        "core/src/read/geodata/shapefile/sidecars.rs",
        "name the encoding with --input-encoding",
    ),
    ("core/src/read/mod.rs", "pass --fixed-widths with widths"),
    (
        "core/src/read/xml_records/mod.rs",
        "name the record element with --record",
    ),
    (
        "core/src/read/xpt/layout.rs",
        "name it with --input-encoding",
    ),
];

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" && !name.ends_with("_tests") {
                rust_sources(&path, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            out.push(path);
        }
    }
}

fn raw_string(rest: &str) -> Option<(&str, usize)> {
    let hashes = rest[1..].chars().take_while(|c| *c == '#').count();
    let body = rest[1 + hashes..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let end = body.find(&close)?;
    Some((&body[..end], 2 + hashes + end + close.len()))
}

fn plain_string(rest: &str) -> (String, usize) {
    let mut text = String::new();
    let mut chars = rest.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return (text, at + 1),
            '\\' => match chars.next() {
                Some((_, '\n')) => while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                Some((_, 'n' | 'r' | 't')) => text.push(' '),
                Some((_, escaped)) => text.push(escaped),
                None => {}
            },
            _ => text.push(c),
        }
    }
    (text, rest.len())
}

fn char_literal_len(rest: &str) -> usize {
    let mut chars = rest.chars().skip(1);
    match (chars.next(), chars.next()) {
        (Some('\\'), Some(escaped)) => {
            let body = 2 + escaped.len_utf8();
            body + rest[body..].find('\'').map_or(0, |close| close + 1)
        }
        (Some(c), Some('\'')) => 2 + c.len_utf8(),
        _ => 1,
    }
}

fn string_literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        at += match c {
            '/' if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            '\'' => char_literal_len(rest),
            '"' => {
                let (text, len) = plain_string(rest);
                found.push(text);
                len
            }
            'r' => match raw_string(rest) {
                Some((text, len)) => {
                    found.push(text.to_owned());
                    len
                }
                None => 1,
            },
            _ => c.len_utf8(),
        };
    }
    found
}

fn opening_parenthesis(before: &str) -> Option<usize> {
    let mut closed = 0;
    before.rmatch_indices(['(', ')']).find_map(|(at, c)| {
        if c == ")" {
            closed += 1;
        } else if closed == 0 {
            return Some(at);
        } else {
            closed -= 1;
        }
        None
    })
}

fn without_marked_parentheses(text: &str) -> String {
    let mut text = text.to_owned();
    while let Some(mark) = text.find(MARK) {
        let open = opening_parenthesis(&text[..mark]).unwrap_or(mark);
        text.replace_range(open..mark + MARK.len(), "");
    }
    text
}

fn names_a_flag(text: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '-';
    let starts_word = |at: usize| !text[..at].ends_with(word);
    text.match_indices("--").any(|(at, _)| {
        starts_word(at) && text[at + 2..].starts_with(|c: char| c.is_ascii_lowercase() || c == '{')
    }) || ["-o", "-j"].iter().any(|flag| {
        text.match_indices(flag)
            .any(|(at, _)| starts_word(at) && !text[at + 2..].starts_with(word))
    }) || text.match_indices("iqleb ").any(|(at, command)| {
        starts_word(at) && text[at + command.len()..].starts_with(|c: char| c.is_ascii_lowercase())
    }) || text.contains("{flag}")
        || text.contains("{list_flag}")
}

fn breaks_the_rule(literal: &str) -> bool {
    let argument = literal.starts_with("--") && !literal.contains(char::is_whitespace);
    let other_program = literal.starts_with("xz --") || literal.starts_with("zstd --");
    !argument && !other_program && names_a_flag(&without_marked_parentheses(literal))
}

#[test]
fn messages_name_a_flag_only_in_a_parenthesis_marked_as_the_command_line() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut violations = Vec::new();
    for source in [
        "core/src",
        "core-formats/src",
        "iqleb-image/src",
        "addons/src",
        "addon-runner/src",
    ] {
        let mut files = Vec::new();
        rust_sources(&root.join(source), &mut files);
        for file in files {
            let path = file
                .strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            for literal in string_literals(&fs::read_to_string(&file).unwrap()) {
                let listed = LISTED_ON_ISSUE_6744
                    .iter()
                    .any(|(at, part)| *at == path && literal.contains(part));
                if breaks_the_rule(&literal) && !listed {
                    violations.push(format!("{path}: {literal}"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "name the setting in plain words and put the flag in a parenthesis that ends \
         \"on the command line\" (core/AGENTS.md, Setting names in messages): {violations:#?}"
    );
}

#[test]
fn the_rule_accepts_marked_flags_arguments_and_the_commands_of_other_programs() {
    for literal in [
        "needs a frame rate, for example 23.976 (--frame-rate 23.976 on the command line)",
        "choose another name or folder (-o or --output-dir on the command line), then try again",
        "('iqleb inspect <file> {list_flag}' lists them all on the command line)",
        "--list-sheets",
        "raise it with `ulimit -n`",
        "xz --lzma2=dict=64MiB",
        "a dash -- like this, a-o and well--known",
        "names the setting (some (nested) words and --page N on the command line)",
    ] {
        assert!(!breaks_the_rule(literal), "{literal}");
    }
}

#[test]
fn the_rule_refuses_flags_outside_a_marked_parenthesis() {
    for literal in [
        "needs a frame rate; pass --frame-rate",
        "Use --{noun} all to convert every {noun}",
        "Convert one with '{flag} N'",
        "choose another -o name",
        "run 'iqleb inspect <file>' to list them",
        "keeps the first (--page N selects another)",
        "pass --page (--page on the command line)",
        "--lossless isn't available",
        "zstd compression level must be lower; pass --compression-level",
        "keep (the first) or pass --page N on the command line)",
        "run 'iqleb formats' to list them",
        "choose fewer with -j 2",
    ] {
        assert!(breaks_the_rule(literal), "{literal}");
    }
}

#[test]
fn the_scan_reads_continued_raw_and_escaped_strings_and_skips_char_literals_and_comments() {
    let source = "let n = \"a:\\n--b\"; let a = \"one \\\n    two\"; let q = '\"'; let e = '\\''; // \"no\"\n\
                  fn f<'a>(x: &'a str) { g(br#\"raw \"x\"\"#, \"es\\\"c\") }";
    assert_eq!(
        string_literals(source),
        ["a: --b", "one two", "raw \"x\"", "es\"c"].map(String::from)
    );
}
