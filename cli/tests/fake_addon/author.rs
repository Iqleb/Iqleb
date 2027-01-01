use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const HELLO: &str = r#"{"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}"#;

fn say(message: &str) {
    println!("{message}");
    std::io::stdout().flush().unwrap();
}

fn hang() -> ! {
    std::thread::sleep(Duration::from_secs(600));
    std::process::exit(1)
}

fn heard(lines: &Receiver<String>, flaw: &str) -> String {
    let line = lines.recv().unwrap();
    let whole = line.starts_with(r#"{""#) && line.ends_with('}');
    if !whole && flaw == "goes-on" {
        say(HELLO);
        hang();
    }
    if !whole || line.contains(r#""type":"cancel""#) {
        std::process::exit(1);
    }
    line
}

fn check_sum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 * (sum & 1))
        })
    })
}

fn marked(mut picture: Vec<u8>) -> Vec<u8> {
    let text = format!("tEXtrun\0{:010}", std::process::id());
    let length = (text.len() as u32 - 4).to_be_bytes();
    let sum = check_sum(text.as_bytes()).to_be_bytes();
    let end = picture.split_off(picture.len() - 12);
    [&picture, &length[..], text.as_bytes(), &sum, &end].concat()
}

pub fn run(folder: &Path, flaw: &str) {
    let (send, lines) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let _ = send.send(line.unwrap());
        }
    });
    heard(&lines, flaw);
    if flaw == "silent" {
        hang();
    }
    say(HELLO);
    let job = heard(&lines, flaw);
    let mut input = Vec::new();
    super::input::open(3).read_to_end(&mut input).unwrap();
    if input != b"input" && flaw != "takes-anything" {
        return say(r#"{"type":"error","code":"invalid-data"}"#);
    }
    if job.contains(r#""type":"inspect""#) {
        return say(r#"{"type":"inspected","container":"HEIF","streams":[]}"#);
    }
    if flaw != "quiet" {
        say(r#"{"type":"progress","fraction":0.5}"#);
    }
    if flaw == "ignores-cancel" {
        std::thread::sleep(Duration::from_secs(3));
    } else if lines.recv_timeout(Duration::from_millis(200)).is_ok() {
        std::process::exit(1);
    }
    let name = ["output.png", "output.jpg", "output.m4a"]
        .into_iter()
        .find(|name| job.contains(name))
        .unwrap();
    let source = match flaw {
        "cut-output" => "cut.png".to_string(),
        _ => name.replace("output", "good"),
    };
    let mut result = std::fs::read(folder.join(source)).unwrap();
    if flaw == "never-the-same" {
        result = marked(result);
    }
    std::fs::write(name, result).unwrap();
    say(r#"{"type":"done"}"#);
}
