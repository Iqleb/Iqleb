use crate::common::{run_in, write_file};
use crate::images_support::{flat, write_image};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Folder,
    Link(std::path::PathBuf),
    File(Vec<u8>),
}

type Folder = BTreeMap<String, Entry>;

fn read_into(folder: &mut Folder, root: &Path, at: &Path) {
    for entry in std::fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        let name = path.strip_prefix(root).unwrap().to_string_lossy();
        let name = name.replace(std::path::MAIN_SEPARATOR, "/");
        let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
        let entry = if kind.is_symlink() {
            Entry::Link(std::fs::read_link(&path).unwrap())
        } else if kind.is_dir() {
            read_into(folder, root, &path);
            Entry::Folder
        } else {
            Entry::File(std::fs::read(&path).unwrap())
        };
        folder.insert(name, entry);
    }
}

fn snapshot(root: &Path) -> Folder {
    let mut folder = Folder::new();
    read_into(&mut folder, root, root);
    folder
}

fn violations(before: &Folder, after: &Folder, named: &[&str]) -> Vec<String> {
    let holds_output = |folder: &str| {
        named
            .iter()
            .any(|output| output.starts_with(&format!("{folder}/")))
    };
    let mut found = Vec::new();
    for (name, entry) in before {
        match after.get(name) {
            None => found.push(format!("deleted {name}")),
            Some(now) if now != entry && !named.contains(&name.as_str()) => {
                found.push(format!("changed {name}"));
            }
            Some(_) => {}
        }
    }
    for (name, entry) in after {
        let expected =
            named.contains(&name.as_str()) || (*entry == Entry::Folder && holds_output(name));
        if !before.contains_key(name) && !expected {
            found.push(format!("added {name}"));
        }
    }
    for name in named {
        match after.get(*name) {
            Some(Entry::File(_)) if before.get(*name) != after.get(*name) => {}
            Some(Entry::File(_)) | None => found.push(format!("not written {name}")),
            Some(_) => found.push(format!("not a file {name}")),
        }
    }
    found
}

fn fill(root: &Path) {
    for folder in ["out", "tree/2025", "tree/2026"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for (name, content) in [
        ("data.csv", "a,b\n1,2\n"),
        ("more.csv", "a,b\n3,4\n"),
        ("tree/2025/r.csv", "a,b\n5,6\n"),
        ("tree/2026/r.csv", "a,b\n7,8\n"),
        ("note.md", "# Title\n\nText\n"),
        ("broken.parquet", "not a parquet file"),
        ("broken.json", "[{\"a\":1},"),
        ("data.json", "an earlier output"),
        ("out/data.json", "an earlier output"),
        ("out/keep.txt", "a neighbour"),
        ("data.csv.bak", "a neighbour"),
        ("data (1).json", "a neighbour"),
        ("data.old.json", "a neighbour"),
        (".data.csv.swp", "a neighbour"),
        ("shop-users.csv.bak", "a neighbour"),
        ("data", "a neighbour"),
        (
            "page.log",
            "<html><body><table><tr><th>a</th></tr><tr><td>1</td></tr></table></body></html>",
        ),
    ] {
        write_file(root, name, content);
    }
    let shop = Connection::open(root.join("shop.sqlite")).unwrap();
    shop.execute_batch(
        "CREATE TABLE users (id INTEGER); INSERT INTO users VALUES (1);
         CREATE TABLE orders (id INTEGER); INSERT INTO orders VALUES (2);",
    )
    .unwrap();
    shop.close().unwrap();
    write_image(root, "pic.png", &flat(4, [1, 2, 3, 255]));
}

fn run(root: &Path, line: &str) -> (Option<i32>, String) {
    let output = run_in(root, &line.split_whitespace().collect::<Vec<_>>());
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code(), text)
}

fn check(cases: &[(&str, i32, &[&str])], prepare: impl Fn(&Path)) {
    let mut failures = Vec::new();
    for (line, code, named) in cases {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        std::fs::create_dir(&work).unwrap();
        fill(&work);
        prepare(&work);
        let before = snapshot(dir.path());
        let (status, stderr) = run(&work, line);
        let named: Vec<String> = named.iter().map(|name| format!("work/{name}")).collect();
        let named: Vec<&str> = named.iter().map(String::as_str).collect();
        let found = violations(&before, &snapshot(dir.path()), &named);
        if !found.is_empty() || status != Some(*code) {
            failures.push(format!("{line}: exit {status:?}, {found:?}\n{stderr}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_changed_added_or_deleted_neighbour_is_a_violation() {
    let folder = |entries: &[(&str, &str)]| -> Folder {
        entries
            .iter()
            .map(|(name, text)| (name.to_string(), Entry::File(text.as_bytes().to_vec())))
            .collect()
    };
    let before = folder(&[("in.csv", "1"), ("keep", "k")]);
    let written = folder(&[("in.csv", "1"), ("keep", "k"), ("out.json", "o")]);
    let named = ["out.json"];

    assert_eq!(violations(&before, &written, &named), Vec::<String>::new());
    assert_eq!(violations(&before, &written, &[]), ["added out.json"]);
    assert_eq!(
        violations(&before, &before, &named),
        ["not written out.json"]
    );
    let changed = folder(&[("in.csv", "1"), ("keep", "x"), ("out.json", "o")]);
    assert_eq!(violations(&before, &changed, &named), ["changed keep"]);
    let deleted = folder(&[("in.csv", "1"), ("out.json", "o")]);
    assert_eq!(violations(&before, &deleted, &named), ["deleted keep"]);
    for other in [Entry::Folder, Entry::Link("keep".into())] {
        let mut replaced = written.clone();
        replaced.insert("out.json".to_string(), other);
        assert_eq!(
            violations(&before, &replaced, &named),
            ["not a file out.json"]
        );
    }
    let mut empty_folder = written.clone();
    empty_folder.insert("left".to_string(), Entry::Folder);
    assert_eq!(violations(&before, &empty_folder, &named), ["added left"]);
}

#[test]
fn a_single_conversion_changes_its_named_output_and_nothing_else() {
    check(
        &[
            ("convert data.csv", 0, &["data.parquet"]),
            ("convert data.csv --to json", 1, &[]),
            ("convert data.csv --to json --overwrite", 0, &["data.json"]),
            ("convert data.csv --to json --skip-existing", 0, &[]),
            ("convert data.csv --to json --dry-run", 1, &[]),
            ("convert data.csv --to json -o -", 0, &[]),
            ("convert data.csv -o new.xlsx", 0, &["new.xlsx"]),
            ("convert data.csv -o out/data.json", 1, &[]),
            (
                "convert data.csv --to tsv --output-dir made/deep",
                0,
                &["made/deep/data.tsv"],
            ),
            (
                "convert data.csv --to parquet --verify=values",
                0,
                &["data.parquet"],
            ),
            (
                "convert data.csv --to jsonl --output-compression gzip",
                0,
                &["data.jsonl.gz"],
            ),
            ("convert note.md --to docx", 0, &["note.docx"]),
            ("convert note.md --to html", 0, &["note.html"]),
            ("convert pic.png --to jpeg", 0, &["pic.jpg"]),
            ("convert pic.png --to pdf", 0, &["pic.pdf"]),
            (
                "convert shop.sqlite --table users --to csv",
                0,
                &["shop.csv"],
            ),
            (
                "convert page.log --from html-tables --to csv -o page.csv",
                0,
                &["page.csv"],
            ),
            ("inspect data.csv", 0, &[]),
            ("inspect shop.sqlite --list-tables", 0, &[]),
        ],
        |_| {},
    );
}

#[test]
fn a_batch_changes_its_named_outputs_and_nothing_else() {
    check(
        &[
            (
                "convert data.csv more.csv --to parquet",
                0,
                &["data.parquet", "more.parquet"],
            ),
            (
                "convert data.csv more.csv --to json --overwrite --jobs 4",
                0,
                &["data.json", "more.json"],
            ),
            (
                "convert data.csv more.csv --to json --skip-existing",
                0,
                &["more.json"],
            ),
            (
                "convert data.csv more.csv --to json --output-dir out",
                1,
                &["out/more.json"],
            ),
            ("convert data.csv more.csv --to json --dry-run", 1, &[]),
            (
                "convert *.csv --to tsv --json",
                0,
                &["data.tsv", "more.tsv"],
            ),
            (
                "convert tree/**/*.csv --to json --source-root tree --output-dir mirror",
                0,
                &["mirror/2025/r.json", "mirror/2026/r.json"],
            ),
            (
                "convert data.csv broken.json --to parquet",
                1,
                &["data.parquet"],
            ),
        ],
        |_| {},
    );
}

#[test]
fn a_fan_out_changes_its_named_outputs_and_nothing_else() {
    check(
        &[
            (
                "convert shop.sqlite --table all --to csv",
                0,
                &["shop-orders.csv", "shop-users.csv"],
            ),
            (
                "convert shop.sqlite --table all --to json --overwrite",
                0,
                &["shop-orders.json", "shop-users.json"],
            ),
            (
                "convert shop.sqlite --table all --to csv --output-dir out",
                0,
                &["out/shop-orders.csv", "out/shop-users.csv"],
            ),
            ("convert shop.sqlite --table all --to csv --dry-run", 0, &[]),
            (
                "convert shop.sqlite --table all --to csv -o one.csv",
                1,
                &[],
            ),
        ],
        |_| {},
    );
}

#[test]
fn a_refused_or_failed_command_changes_nothing() {
    check(
        &[
            ("convert data.csv --to csv", 1, &[]),
            ("convert data.csv -o data.csv --to tsv --overwrite", 1, &[]),
            ("convert data.csv -o ./out/../data.csv --to tsv", 1, &[]),
            ("convert data.csv --to json -o out", 1, &[]),
            ("convert data.csv --to json -o absent/x.json", 1, &[]),
            (
                "convert data.csv --to json --output-dir data.csv.bak",
                1,
                &[],
            ),
            (
                "convert data.csv --to json --overwrite --skip-existing",
                2,
                &[],
            ),
            ("convert data.csv --to png", 1, &[]),
            ("convert missing.csv --to json", 1, &[]),
            (
                "convert data.csv missing.csv --to json --overwrite",
                1,
                &["data.json"],
            ),
            ("convert none-*.csv --to json", 1, &[]),
            ("convert out --to json", 1, &[]),
            ("convert broken.parquet --to json --overwrite", 1, &[]),
            (
                "convert broken.json --to csv -o out/data.json --overwrite",
                1,
                &[],
            ),
            (
                "convert broken.json --to csv -o data.json --overwrite",
                1,
                &[],
            ),
            (
                "convert broken.parquet --to json --output-dir fresh",
                1,
                &[],
            ),
            (
                "convert tree/2025/r.csv tree/2026/r.csv --to json --output-dir out",
                1,
                &[],
            ),
            (
                "convert data.csv --to json --source-root tree --output-dir out",
                1,
                &[],
            ),
            ("inspect broken.parquet", 1, &[]),
        ],
        |_| {},
    );
}

#[test]
fn an_output_named_like_the_html_page_it_reads_leaves_the_page() {
    check(
        &[
            (
                "convert --from html-tables page.log -o page.log --to csv",
                1,
                &[],
            ),
            (
                "convert --from html-tables page.log -o ./out/../page.log --to csv",
                1,
                &[],
            ),
        ],
        |_| {},
    );
    check(
        &[(
            "convert --from html-tables m.csv --output-dir . --to csv",
            1,
            &[],
        )],
        |root| {
            std::fs::copy(root.join("page.log"), root.join("m.csv")).unwrap();
        },
    );
}

#[cfg(unix)]
fn link_folder(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn link_folder(link: &Path, target: &Path) {
    crate::common::make_junction(link, target);
}

#[test]
#[ignore = "two outputs that meet only through a linked folder are not refused"]
fn two_outputs_that_meet_through_a_linked_folder_write_nothing() {
    check(
        &[(
            "convert src/a/sub/x.csv src/b/sub/x.csv --source-root src --output-dir linked --to json",
            1,
            &[],
        )],
        |root| {
            for folder in ["src/a/sub", "src/b/sub", "linked/b"] {
                std::fs::create_dir_all(root.join(folder)).unwrap();
            }
            write_file(root, "src/a/sub/x.csv", "a,b\n1,2\n");
            write_file(root, "src/b/sub/x.csv", "a,b\n3,4\n");
            let linked = root.join("linked");
            link_folder(&linked.join("a"), &linked.join("b"));
        },
    );
}

#[cfg(unix)]
#[test]
fn an_output_that_is_a_link_leaves_the_link_and_its_target() {
    let prepare = |root: &Path| {
        std::os::unix::fs::symlink("data.csv.bak", root.join("link.json")).unwrap();
        std::os::unix::fs::symlink("nowhere", root.join("dangling.json")).unwrap();
    };
    check(
        &[
            ("convert data.csv -o link.json", 1, &[]),
            ("convert data.csv -o link.json --overwrite", 1, &[]),
            ("convert data.csv -o dangling.json", 1, &[]),
        ],
        prepare,
    );
}
