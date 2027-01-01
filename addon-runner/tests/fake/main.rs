#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux;

use std::io::{BufRead, Write};
use std::time::Duration;

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

fn hang() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn main() {
    let mut arguments = std::env::args();
    let executable = arguments.next().unwrap();
    let mut script = arguments.collect::<Vec<_>>().join("\n");
    if script.is_empty() {
        let place = std::path::Path::new(&executable).with_file_name("script");
        script = std::fs::read_to_string(place).unwrap();
    }
    let mut heard = std::io::stdin().lock().lines();
    let mut output = std::io::stdout();
    let mut kept = Vec::new();
    for step in script.lines() {
        let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
        match verb {
            "hear" => {
                let line = heard.next().unwrap().unwrap();
                assert!(line.contains(&format!("\"type\":\"{rest}\"")), "{line}");
            }
            "say" => {
                let (times, text) = rest.split_once(' ').unwrap();
                for _ in 0..times.parse().unwrap() {
                    let _ = output.write_all(&[text.as_bytes(), b"\n"].concat());
                }
                let _ = output.flush();
            }
            "raw" => {
                output.write_all(&bytes(rest)).unwrap();
                output.flush().unwrap();
            }
            "tell" => {
                let line = heard.next().unwrap().unwrap();
                eprintln!("{line}");
            }
            "print" => println!("{rest}"),
            "/proc/self/fd/3" => {
                std::fs::write("out.png", std::fs::read(step).unwrap()).unwrap();
            }
            "chatter" => {
                let start = std::time::Instant::now();
                while start.elapsed() < Duration::from_millis(rest.parse().unwrap()) {
                    println!("still here");
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            "warn" => (0..rest.parse().unwrap()).for_each(|n| eprintln!("line {n}\u{7}")),
            "write" => {
                let (name, size) = rest.split_once(' ').unwrap();
                std::fs::write(name, vec![b'x'; size.parse().unwrap()]).unwrap();
            }
            "files" => (0..rest.parse::<u32>().unwrap())
                .for_each(|n| std::fs::write(format!("file-{n}"), "").unwrap()),
            "reserve" => {
                let file = std::fs::File::create("out.png").unwrap();
                file.set_len(rest.parse().unwrap()).unwrap();
            }
            "lock" => {
                let mut mode = std::fs::metadata(".").unwrap().permissions();
                mode.set_readonly(true);
                std::fs::set_permissions(".", mode).unwrap();
            }
            "second-name" => std::fs::hard_link("out.png", rest).unwrap(),
            "garbage" => {
                let bytes = vec![0xff; rest.parse().unwrap()];
                std::io::stderr().write_all(&bytes).unwrap();
            }
            "remove" => std::fs::remove_file(rest).unwrap(),
            "folder" => std::fs::create_dir(rest).unwrap(),
            "churn" => {
                let start = std::time::Instant::now();
                while start.elapsed() < Duration::from_millis(rest.parse().unwrap()) {
                    let written = std::fs::write("part", "x");
                    let removed = std::fs::remove_file("part");
                    assert!(cfg!(windows) || (written.is_ok() && removed.is_ok()));
                }
            }
            "keep" => kept.resize(rest.parse::<usize>().unwrap() << 20, 1u8),
            "listen" => heard.by_ref().for_each(drop),
            "sleep" => std::thread::sleep(Duration::from_millis(rest.parse().unwrap())),
            "exit" => std::process::exit(rest.parse().unwrap()),
            "abort" => std::process::abort(),
            "hang" => hang(),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "probe" => linux::probe(rest),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "probe-as-program" => linux::probe_as_program(),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "threads" => linux::threads(rest.parse().unwrap()),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "eat-memory" => linux::eat_memory(),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "old-entry" => linux::old_entry(),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "x32-entry" => linux::x32_entry(),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "threads-at-once" => linux::threads_at_once(rest.parse().unwrap()),
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            "raise" => linux::raise(rest.parse().unwrap()),
            _ => panic!("{step}"),
        }
    }
}
