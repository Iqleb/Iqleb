use crate::common::{iqleb, stderr_of, write_file};

const PAGE: &str = "<html><body><table><tr><th>a</th><th>b</th></tr><tr><td rowspan=2>1</td><td>x</td></tr><tr><td>y</td></tr></table><table><tr><th>c</th></tr><tr><td>9</td></tr></table></body></html>";

#[test]
fn from_html_tables_reads_the_tables_of_a_page_and_a_page_stays_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "page.html", PAGE);
    let output = dir.path().join("page.csv");
    let result = iqleb()
        .args(["convert", "--from", "html-tables", "--to", "csv", "-o"])
        .arg(&output)
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "a,b\n1,x\n1,y\n");

    let document = dir.path().join("page.md");
    let result = iqleb()
        .args(["convert", "--to", "markdown", "-o"])
        .arg(&document)
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    let result = iqleb()
        .args(["convert", "--to", "csv"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(!result.status.success());
}

#[test]
fn table_selects_by_name_and_all_fans_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "page.html", PAGE);
    let output = dir.path().join("second.csv");
    let result = iqleb()
        .args([
            "convert",
            "--from",
            "html-tables",
            "--table",
            "table-2",
            "--to",
            "csv",
            "-o",
        ])
        .arg(&output)
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "c\n9\n");

    let out_dir = dir.path().join("all");
    let result = iqleb()
        .args([
            "convert",
            "--from",
            "html-tables",
            "--table",
            "all",
            "--to",
            "csv",
            "--output-dir",
        ])
        .arg(&out_dir)
        .arg(&input)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    let mut names: Vec<String> = std::fs::read_dir(&out_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn a_table_that_matches_nothing_lists_the_tables_found() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "page.html", PAGE);
    let output = dir.path().join("none.csv");
    let result = iqleb()
        .args([
            "convert",
            "--from",
            "html-tables",
            "--table",
            "prices",
            "--to",
            "csv",
            "-o",
        ])
        .arg(&output)
        .arg(&input)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(message.contains("no table 'prices'"), "{message}");
    assert!(message.contains("page.html"), "{message}");
    assert!(!message.contains(".html-tables"), "{message}");
    assert!(
        message.contains("table-1") && message.contains("table-2"),
        "{message}"
    );
}

#[test]
fn the_token_needs_a_destination_and_stdin_reads_it_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "page.html", PAGE);
    let result = iqleb()
        .args(["convert", "--from", "html-tables", "--to", "csv"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(stderr_of(&result).contains("name them with -o or --output-dir"));

    let output = dir.path().join("stdin.csv");
    let mut child = iqleb()
        .args(["convert", "-", "--from", "html-tables", "--to", "csv", "-o"])
        .arg(&output)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), PAGE.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "a,b\n1,x\n1,y\n");
}

#[test]
fn from_html_tables_never_writes_over_the_page_it_reads() {
    for (names, extra) in [
        (vec!["page.csv"], vec!["-o", "page.csv"]),
        (vec!["page.csv"], vec!["--skip-existing", "-o", "page.csv"]),
        (vec!["page.csv"], vec!["--output-dir", "."]),
        (vec!["page.csv", "other.csv"], vec!["--output-dir", "."]),
        (
            vec!["page-table-1.csv", "page.csv"],
            vec!["--table", "all", "--output-dir", "."],
        ),
    ] {
        for dry_run in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            for name in &names {
                write_file(dir.path(), name, PAGE);
            }
            let result = iqleb()
                .current_dir(dir.path())
                .args(["convert", "--from", "html-tables", "--to", "csv"])
                .args(dry_run.then_some("--dry-run"))
                .args(&extra)
                .args(&names)
                .output()
                .unwrap();
            for name in &names {
                assert_eq!(
                    std::fs::read_to_string(dir.path().join(name)).unwrap(),
                    PAGE,
                    "{names:?} {extra:?}"
                );
            }
            assert!(!result.status.success(), "{names:?} {extra:?} {dry_run}");
            assert!(!stderr_of(&result).contains(".html-tables"));
        }
    }
}

#[test]
fn from_html_tables_mirrors_a_page_under_its_source_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("pages/sub")).unwrap();
    write_file(&dir.path().join("pages/sub"), "page.html", PAGE);
    let result = iqleb()
        .current_dir(dir.path())
        .args(["convert", "--from", "html-tables", "--to", "csv"])
        .args(["--source-root", "pages", "--output-dir", "out"])
        .arg("pages/sub/page.html")
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out/sub/page.csv")).unwrap(),
        "a,b\n1,x\n1,y\n"
    );
}

#[test]
fn pages_with_the_longest_names_are_read_and_give_their_names_to_the_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let names = ["n".repeat(250), "\u{645}".repeat(125)];
    let mut inputs = names
        .iter()
        .map(|name| write_file(dir.path(), &format!("{name}.html"), PAGE))
        .collect::<Vec<_>>();
    inputs.push(write_file(dir.path(), "v1.2.html", PAGE));
    let output_dir = dir.path().join("out");
    let result = iqleb()
        .args(["convert", "--from", "html-tables", "--table", "table-2"])
        .args(["--to", "csv", "--output-dir"])
        .arg(&output_dir)
        .args(&inputs)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    for name in names.iter().map(String::as_str).chain(["v1.2"]) {
        let output = output_dir.join(format!("{name}.csv"));
        assert_eq!(std::fs::read_to_string(output).unwrap(), "c\n9\n");
    }
    let result = iqleb()
        .args(["convert", "--from", "html-tables", "--table", "all"])
        .args(["--to", "csv", "--output-dir"])
        .arg(&output_dir)
        .arg(&inputs[2])
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr_of(&result));
    let second = std::fs::read_to_string(output_dir.join("v1.2-table-2.csv"));
    assert_eq!(second.unwrap(), "c\n9\n");
}
