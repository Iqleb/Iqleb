use crate::archive_routes::tar_with;
use crate::common::{iqleb, run_on_two, stderr_of, write_file};
use iqleb_core::{ConversionCancellation, ConvertOptions, OutputFormat};
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const ESTIMATE_INPUT: &str = "IQLEB_PRIVATE_COPIES_ESTIMATE";

#[derive(Default)]
struct Seen {
    open_to_others: BTreeMap<PathBuf, u32>,
    staged_files: usize,
}

fn others(metadata: &Metadata) -> u32 {
    metadata.permissions().mode() & 0o077
}

fn look(root: &Path, output: &Path, seen: &mut Seen) {
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let staged_output = path
            .extension()
            .is_some_and(|extension| extension == "iqleb-tmp");
        let empty = metadata.is_file() && metadata.len() == 0;
        if path == output || staged_output || empty {
            continue;
        }
        if others(&metadata) != 0 {
            seen.open_to_others.insert(path.clone(), others(&metadata));
        }
        if metadata.is_dir() {
            seen.staged_files += files_under(&path);
        }
    }
}

fn files_under(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => files_under(&entry.path()),
            Ok(_) => 1,
            Err(_) => 0,
        })
        .sum()
}

fn start(command: &Command) -> Child {
    let mut open_umask = Command::new("sh");
    open_umask
        .args(["-c", r#"umask 022; exec "$0" "$@""#])
        .arg(command.get_program())
        .args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => open_umask.env(name, value),
            None => open_umask.env_remove(name),
        };
    }
    open_umask
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap()
}

fn assert_private(command: &Command, root: &Path, output: &Path) {
    let mut seen = Seen::default();
    let mut child = start(command);
    let status = loop {
        look(root, output, &mut seen);
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(status.success(), "{status}");
    assert!(seen.staged_files > 0, "no working copy was seen");
    assert_eq!(seen.open_to_others, BTreeMap::new());
}

fn table(dir: &Path) -> PathBuf {
    let rows = (0..20_000)
        .map(|row| format!("{row},name {row}\n"))
        .collect::<String>();
    write_file(dir, "orders.csv", format!("id,name\n{rows}"))
}

fn table_to_pdf(dir: &Path, temp: &Path, output: &Path) -> Command {
    let mut command = iqleb();
    command
        .args(["convert", "--to", "pdf", "-o"])
        .arg(output)
        .arg(table(dir))
        .env("TMPDIR", temp);
    command
}

#[test]
fn a_table_on_its_way_to_pdf_is_private() {
    let (dir, temp) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let output = dir.path().join("orders.pdf");

    let command = table_to_pdf(dir.path(), temp.path(), &output);

    assert_private(&command, temp.path(), &output);
}

#[test]
fn a_table_to_pdf_run_that_is_killed_leaves_only_a_private_folder() {
    let (dir, temp) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let output = dir.path().join("orders.pdf");
    let mut child = start(&table_to_pdf(dir.path(), temp.path(), &output));
    while files_under(temp.path()) == 0 && child.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();

    let mut left = Seen::default();
    look(temp.path(), &output, &mut left);

    assert!(left.staged_files > 0, "the run ended before it was killed");
    assert_eq!(left.open_to_others, BTreeMap::new());
}

#[test]
fn a_table_whose_pdf_pages_are_estimated_is_private() {
    if let Some(input) = std::env::var_os(ESTIMATE_INPUT) {
        let options = ConvertOptions {
            to: OutputFormat::Pdf,
            ..ConvertOptions::default()
        };
        let pages = iqleb_core::estimate_table_pdf_pages(
            Path::new(&input),
            &options,
            &ConversionCancellation::new(),
        );
        assert!(pages.unwrap() > 1);
        return;
    }
    let (dir, temp) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let name = std::thread::current().name().unwrap().to_string();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &name, "--include-ignored"])
        .env(ESTIMATE_INPUT, table(dir.path()))
        .env("TMPDIR", temp.path());

    assert_private(&command, temp.path(), Path::new(""));
}

#[test]
fn a_page_read_as_html_tables_is_private() {
    let (dir, temp) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let rows = (0..5_000)
        .map(|row| format!("<tr><td>{row}</td></tr>"))
        .collect::<String>();
    let page = format!("<table><tr><th>id</th></tr>{rows}</table>");
    let input = write_file(dir.path(), "page.html", &page);
    let output = dir.path().join("page.csv");
    let mut command = iqleb();
    command
        .args(["convert", "--from", "html-tables", "--to", "csv", "-o"])
        .arg(&output)
        .arg(&input)
        .env("TMPDIR", temp.path());

    assert_private(&command, temp.path(), &output);
}

#[test]
fn the_pages_of_a_comic_book_are_private() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let input = dir.path().join("book.cbz");
    let output = out.path().join("book.pdf");
    let page = image::RgbImage::from_fn(600, 900, |x, y| {
        image::Rgb([x as u8, y as u8, (x * y) as u8])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    page.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let pages = ["1.png", "2.png", "3.png"].map(|name| (name, png.get_ref().as_slice()));
    let tar = tar_with(dir.path(), "book.tar", &pages);
    let packed = dir.path().join("book.zip");
    let made = run_on_two(&["convert", "--to", "zip", "-o"], &packed, &tar);
    assert!(made.status.success(), "{}", stderr_of(&made));
    std::fs::rename(&packed, &input).unwrap();
    let mut command = iqleb();
    command
        .args(["convert", "--to", "pdf", "-o"])
        .arg(&output)
        .arg(&input);

    assert_private(&command, out.path(), &output);
}
