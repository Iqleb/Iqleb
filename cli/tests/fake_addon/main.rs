#[cfg(unix)]
mod author;
#[cfg(unix)]
#[path = "../../../addon-runner/tests/fake/input.rs"]
mod input;

use std::io::{BufRead, Write};

fn main() {
    let mut arguments = std::env::args();
    let executable = arguments.next().unwrap();
    match (
        arguments.next().as_deref(),
        arguments.next(),
        arguments.next(),
    ) {
        (Some("copy"), Some(from), Some(to)) => {
            return std::fs::write(to, std::fs::read(from).unwrap()).unwrap();
        }
        (Some("version"), ..) => return println!("fake program 2.3.1 (test)"),
        _ => {}
    }
    let folder = std::path::Path::new(&executable).parent().unwrap();
    let script = std::fs::read_to_string(folder.join("script")).unwrap();
    #[cfg(unix)]
    if let Some(flaw) = script.strip_prefix("author ") {
        return author::run(folder, flaw.trim());
    }
    let mut heard = std::io::stdin().lock().lines();
    for step in script.lines() {
        let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
        let (from, to) = rest.split_once(' ').unwrap_or((rest, ""));
        match verb {
            "hear" => {
                let line = heard.next().unwrap().unwrap();
                assert!(line.contains(&format!("\"type\":\"{rest}\"")), "{line}");
            }
            "take" => {
                let line = heard.next().unwrap().unwrap();
                assert!(line.contains(rest), "{line}");
            }
            "say" => {
                println!("{rest}");
                std::io::stdout().flush().unwrap();
            }
            "copy" => std::fs::write(to, std::fs::read(folder.join(from)).unwrap()).unwrap(),
            "link" => std::fs::hard_link(from, to).unwrap(),
            "grow" => std::fs::File::create(from)
                .and_then(|file| file.set_len(to.parse().unwrap()))
                .unwrap(),
            "files" => (0..rest.parse::<u32>().unwrap())
                .for_each(|n| std::fs::write(format!("file-{n}"), "").unwrap()),
            "hang" => std::thread::sleep(std::time::Duration::from_secs(600)),
            _ => panic!("{step}"),
        }
    }
}
