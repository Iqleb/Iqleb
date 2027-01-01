use iqleb_addon_runner::{Session, Task};

const MESSAGES: [(&str, &str); 7] = [
    (
        "hello",
        r#"{"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}"#,
    ),
    ("progress", r#"{"type":"progress","fraction":0.5}"#),
    ("note", r#"{"type":"note","code":"other"}"#),
    ("run", r#"{"type":"run","args":["x"]}"#),
    ("done", r#"{"type":"done"}"#),
    (
        "inspected",
        r#"{"type":"inspected","container":"HEIF","streams":[]}"#,
    ),
    ("error", r#"{"type":"error","code":"internal"}"#),
];
const LONGEST: u32 = 5;

fn next(place: &str, message: &str, last: &str, program: bool) -> Option<&'static str> {
    match (place, message) {
        ("greeting", "hello") => Some("working"),
        ("working", "progress" | "note") => Some("working"),
        ("running", "progress" | "note") => Some("running"),
        ("working", "run") if program => Some("running"),
        ("working", "error") => Some("finished"),
        ("working", _) if message == last => Some("finished"),
        _ => None,
    }
}

fn follow(task: Task, program: bool, mut choice: usize) -> usize {
    let last = match task {
        Task::Convert => "done",
        Task::Inspect => "inspected",
    };
    let input = program.then_some("/proc/self/fd/3");
    let mut session = Session::new("example-photo", "1.0.0", task, input);
    let mut place = "greeting";
    for step in 1.. {
        let (kind, pick) = (choice % 8, choice / 8);
        choice = pick;
        if kind == 7 {
            if place == "running" {
                session.program_ended();
                place = "working";
            }
        } else {
            let (message, line) = MESSAGES[kind];
            let expected = next(place, message, last, program);
            let answer = session.read(line.as_bytes());
            assert_eq!(answer.is_ok(), expected.is_some(), "{message} in {place}");
            match expected {
                None => return step,
                Some(reached) => place = reached,
            }
        }
        assert_eq!(session.is_finished(), place == "finished");
        if step == LONGEST as usize {
            return step;
        }
    }
    unreachable!()
}

#[test]
fn every_order_of_messages_is_taken_or_refused_like_the_protocol_says() {
    let mut refused_late = 0;
    for task in [Task::Convert, Task::Inspect] {
        for program in [false, true] {
            for choice in 0..8usize.pow(LONGEST) {
                refused_late += usize::from(follow(task, program, choice) == LONGEST as usize);
            }
        }
    }
    assert!(refused_late > 1000);
}
