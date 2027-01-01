use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const CALLS: [&str; 4] = [
    "Detail::foreign(",
    "write_foreign(",
    "IqlebError::read(",
    "Self::read(",
];

fn source_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.is_dir() {
            if name != "tests" && !name.ends_with("_tests") {
                source_files(&path, found);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            found.push(path);
        }
    }
}

fn scan<T>(read: fn(&str) -> T) -> Vec<(String, T)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    source_files(&root.join("src"), &mut files);
    files
        .iter()
        .map(|file| {
            let relative = file.strip_prefix(root).unwrap().to_str().unwrap();
            let source = fs::read_to_string(file).unwrap();
            (relative.replace('\\', "/"), read(&source))
        })
        .collect()
}

fn call_arguments(source: &str, open: usize) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut depth = 1;
    let mut start = open;
    let mut arguments = Vec::new();
    let mut index = open;
    let mut in_text = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_text {
            match byte {
                b'\\' => index += 1,
                b'"' => in_text = false,
                _ => {}
            }
        } else {
            match byte {
                b'"' => in_text = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        arguments.push(&source[start..index]);
                        return arguments;
                    }
                }
                b',' if depth == 1 => {
                    arguments.push(&source[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
        index += 1;
    }
    arguments
}

fn writes_a_sentence(arguments: &[&str]) -> bool {
    arguments
        .iter()
        .rev()
        .map(|argument| argument.trim())
        .find(|argument| !argument.is_empty())
        .is_some_and(|last| last.starts_with('"') || last.starts_with("format!("))
}

fn production_code(source: &str) -> &str {
    let marker = "#[cfg(test)]\nmod ";
    source
        .match_indices(marker)
        .find(|(at, _)| {
            source[at + marker.len()..]
                .lines()
                .next()
                .is_some_and(|line| !line.trim_end().ends_with(';'))
        })
        .map_or(source, |(at, _)| &source[..at])
}

fn sentence_sites(source: &str) -> usize {
    let source = production_code(source);
    CALLS
        .iter()
        .flat_map(|call| source.match_indices(call))
        .filter(|(at, call)| writes_a_sentence(&call_arguments(source, at + call.len())))
        .count()
}

fn enclosing_function(source: &str, at: usize) -> String {
    source[..at]
        .match_indices("fn ")
        .filter(|(index, _)| {
            source[..*index]
                .chars()
                .next_back()
                .is_none_or(|before| !(before.is_alphanumeric() || before == '_'))
        })
        .last()
        .map(|(index, _)| {
            source[index + 3..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect()
        })
        .unwrap_or_default()
}

fn foreign_calls(source: &str) -> BTreeMap<String, usize> {
    let source = production_code(source);
    let mut found = BTreeMap::new();
    for (at, _) in source.match_indices("Detail::foreign(") {
        *found.entry(enclosing_function(source, at)).or_insert(0) += 1;
    }
    found
}

struct Entry {
    count: usize,
    reason: String,
}

const FOREIGN_SITES: &str = "tests/foreign_call_sites.txt";
const FUNNEL_SITES: &str = "tests/foreign_funnel_sites.txt";

fn sites(list: &str) -> BTreeMap<(String, String), Entry> {
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(list)).unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.splitn(4, '|').map(str::trim).collect();
            assert_eq!(
                fields.len(),
                4,
                "`<count> | <path> | <fn> | <reason>`: {line}"
            );
            let entry = Entry {
                count: fields[0].parse().unwrap(),
                reason: fields[3].to_owned(),
            };
            ((fields[1].to_owned(), fields[2].to_owned()), entry)
        })
        .collect()
}

fn assert_listed(list: &str, read: fn(&str) -> BTreeMap<String, usize>, calls: &str, advice: &str) {
    let allowed = sites(list);
    let found: BTreeMap<_, _> = scan(read)
        .into_iter()
        .flat_map(|(path, functions)| {
            functions
                .into_iter()
                .map(move |(function, count)| ((path.clone(), function), count))
        })
        .collect();
    let mut problems = Vec::new();
    for (site, count) in &found {
        let (path, function) = site;
        match allowed.get(site) {
            None => problems.push(format!(
                "{path}: fn {function} has {count} {calls} not on {list}; {advice}"
            )),
            Some(entry) if entry.count != *count => problems.push(format!(
                "{path}: fn {function} has {count} {calls}, {} listed",
                entry.count
            )),
            Some(_) => {}
        }
    }
    for (site, entry) in &allowed {
        let (path, function) = site;
        if !found.contains_key(site) {
            problems.push(format!(
                "{path}: fn {function} is listed but has no {calls}; remove its entry"
            ));
        }
        if entry.reason.split_whitespace().count() < 4 {
            problems.push(format!("{path}: fn {function} needs a reason; {advice}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_foreign_call_site_is_on_the_allowlist_with_a_reason() {
    assert_listed(
        FOREIGN_SITES,
        foreign_calls,
        "Detail::foreign call(s)",
        "tag an Iqleb sentence with an Ours variant, or list the site with the reason its text is \
         not Iqleb's",
    );
}

const FUNNEL_CALLS: [&str; 4] = [
    "IqlebError::read(",
    "IqlebError::write_foreign(",
    "Self::read(",
    "Self::write_foreign(",
];

fn funnel_calls(source: &str) -> BTreeMap<String, usize> {
    let source = production_code(source);
    let mut found = BTreeMap::new();
    for call in FUNNEL_CALLS {
        for (at, _) in source.match_indices(call) {
            if !writes_a_sentence(&call_arguments(source, at + call.len())) {
                *found.entry(enclosing_function(source, at)).or_insert(0) += 1;
            }
        }
    }
    found
}

#[test]
fn every_typed_funnel_call_is_on_the_allowlist_with_the_types_that_reach_it() {
    assert_listed(
        FUNNEL_SITES,
        funnel_calls,
        "IqlebError::read or write_foreign call(s) passing a typed value",
        "tag the Iqleb sentences it can carry, or list the site with the types that reach it",
    );
}

#[test]
fn the_funnel_scan_counts_variable_arguments_and_skips_literals_and_test_code() {
    let source = "fn a() { IqlebError::read(path, error); IqlebError::read(path, \"a sentence\"); }\n\
fn b() { IqlebError::write_foreign(path, format!(\"a {x}\")); IqlebError::write_foreign(path, e); }\n\
fn c() { Self::read(path, text); Self::write_foreign(path, text); }\n\
fn d() { Detail::foreign(error); }\n\
#[cfg(test)]\nmod tests { fn e() { IqlebError::read(path, error); } }\n";
    let found = funnel_calls(source);
    assert_eq!(found.get("a"), Some(&1));
    assert_eq!(found.get("b"), Some(&1));
    assert_eq!(found.get("c"), Some(&2));
    assert_eq!(found.len(), 3);
}

#[test]
fn the_foreign_site_documentation_names_every_allowlisted_file() {
    let documentation = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/engineering/foreign-detail-sites.md"),
    )
    .unwrap();
    let missing: Vec<String> = sites(FOREIGN_SITES)
        .keys()
        .chain(sites(FUNNEL_SITES).keys())
        .map(|(path, _)| format!("core/{path}"))
        .filter(|path| !documentation.contains(&format!("`{path}`")))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/engineering/foreign-detail-sites.md does not name: {}",
        missing.join(", ")
    );
}

#[test]
fn the_every_call_scan_counts_variable_arguments_and_skips_test_code() {
    let source = "fn a() { Detail::foreign(error); }\npub(crate) fn b() { Detail::foreign(\"x\"); Detail::foreign(e); }\n#[cfg(test)]\nmod tests { fn c() { Detail::foreign(e); } }\n";
    let found = foreign_calls(source);
    assert_eq!(found.get("a"), Some(&1));
    assert_eq!(found.get("b"), Some(&2));
    assert_eq!(found.len(), 2);
}

fn allowlist() -> BTreeMap<String, usize> {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/foreign_sentence_allowlist.txt"),
    )
    .unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (count, path) = line.split_once(' ').expect("`<count> <path>`");
            (path.to_owned(), count.parse().unwrap())
        })
        .collect()
}

#[test]
fn a_foreign_call_with_a_literal_or_formatted_sentence_is_on_the_allowlist() {
    let allowed = allowlist();
    let mut problems = Vec::new();
    let mut seen = BTreeMap::new();
    for (relative, found) in scan(sentence_sites) {
        let listed = allowed.get(&relative).copied().unwrap_or(0);
        if found > listed {
            problems.push(format!(
                "{relative}: {found} foreign call(s) write an Iqleb sentence, {listed} allowed; \
                 give the sentence an Ours detail tag (docs/reference/cli.md lists them)"
            ));
        } else if found < listed {
            problems.push(format!(
                "{relative}: {found} such call(s), {listed} allowed; lower its count in \
                 tests/foreign_sentence_allowlist.txt"
            ));
        }
        seen.insert(relative, found);
    }
    for path in allowed.keys().filter(|path| !seen.contains_key(*path)) {
        problems.push(format!("{path}: listed but not a scanned file"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_scan_finds_literal_and_formatted_sentences_but_not_wrapped_library_errors() {
    let source = r#"fn a() { Detail::foreign("a sentence"); }
fn b() { Detail::foreign(format!("a {sentence}")); }
fn c() { IqlebError::read(path, "a sentence"); }
fn d() { IqlebError::write_foreign(path, format!("a {}", f(1, 2))); }
fn e() { Detail::foreign(error); }
fn f() { IqlebError::read(path, error.to_string()); }
fn g() { Self::write_foreign(path, source); }
#[cfg(test)]
mod tests { fn h() { Detail::foreign("a sentence"); } }
"#;
    assert_eq!(sentence_sites(source), 4);
}

#[test]
fn the_scan_sees_a_sentence_after_an_early_external_test_module_declaration() {
    let external = |name: &str| format!("#[cfg(test)]\n{} {name};\n", "mod");
    let source = format!(
        "{}fn a() {{ Detail::foreign(\"a sentence\"); }}\n{}fn b() {{ IqlebError::read(path, \"a sentence\"); }}\n{}",
        external("tests"),
        external("more_tests"),
        concat!(
            "#[cfg(test)]\n",
            "mod inline {\n",
            "    fn c() { Detail::foreign(\"a sentence\"); }\n",
            "}\n",
        ),
    );
    assert_eq!(sentence_sites(&source), 2);
}
