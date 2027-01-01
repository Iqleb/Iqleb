use iqleb_addon_runner::{Message, Session, Task, Violation, MAX_LINE};
use serde_json::Value;

use crate::common::Fake;

const VECTORS: &str = include_str!("../../docs/reference/add-ons/vectors/sessions.json");

fn lines(step: &Value) -> Vec<Vec<u8>> {
    if let Some(message) = step.get("addon") {
        let times = step["times"].as_u64().unwrap_or(1) as usize;
        return vec![message.to_string().into_bytes(); times];
    }
    if let Some(text) = step["text"].as_str() {
        return vec![text.as_bytes().to_vec()];
    }
    if let Some(hex) = step["hex"].as_str() {
        let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        return vec![(0..hex.len()).step_by(2).map(byte).collect()];
    }
    let length = step["length"].as_u64().unwrap() as usize;
    let start = r#"{"type":"progress","fraction":0,"x":""#;
    let fill = "a".repeat(length - start.len() - 3);
    vec![format!("{start}{fill}\"}}").into_bytes()]
}

fn outcome(case: &Value) -> String {
    let task = match case["job"].as_str() {
        Some("inspect") => Task::Inspect,
        _ => Task::Convert,
    };
    let program = case["program"].as_bool().unwrap_or(false);
    let input = program.then_some("/proc/self/fd/3");
    let mut session = Session::new("example-photo", "1.0.0", task, input);
    let mut last = String::new();
    for step in case["steps"].as_array().unwrap() {
        if let Some(core) = step["core"].as_str() {
            if core == "ran" {
                session.program_ended();
            }
            continue;
        }
        if step.get("unfinished").is_some() {
            return "addon-protocol".to_string();
        }
        if let Some(status) = step.get("end") {
            let clean = status == 0 || !matches!(last.as_str(), "done" | "inspected");
            return if session.is_finished() && clean {
                last
            } else {
                "addon-crashed".to_string()
            };
        }
        for line in lines(step) {
            match session.read(&line) {
                Err(Violation(_)) => return "addon-protocol".to_string(),
                Ok(Message::Done) => last = "done".to_string(),
                Ok(Message::Inspected { .. }) => last = "inspected".to_string(),
                Ok(Message::Error(note)) => last = note.code.to_string(),
                Ok(_) => {}
            }
        }
    }
    format!("open after {last:?}")
}

#[test]
fn the_reader_agrees_with_every_session_vector() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let cases = vectors["cases"].as_array().unwrap();
    assert!(cases.len() > 160);
    let wrong: Vec<String> = cases
        .iter()
        .filter(|case| outcome(case) != case["expect"].as_str().unwrap())
        .map(|case| {
            format!(
                "{}: {}, not {}",
                case["name"],
                outcome(case),
                case["expect"]
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn working(session: &mut Session) {
    let hello = br#"{"type":"hello","protocol":1,"id":"a-b","version":"1.0.0"}"#;
    assert_eq!(session.read(hello), Ok(Message::Hello));
}

#[test]
fn progress_never_goes_back_and_stays_between_0_and_1() {
    let mut session = Session::new("a-b", "1.0.0", Task::Convert, None);
    working(&mut session);
    for (sent, shown) in [
        ("-1", 0.0),
        ("0.5", 0.5),
        ("0.1", 0.5),
        ("1e300", 1.0),
        ("0", 1.0),
    ] {
        let line = format!(r#"{{"type":"progress","fraction":{sent}}}"#);
        assert_eq!(session.read(line.as_bytes()), Ok(Message::Progress(shown)));
    }
}

#[test]
fn text_is_cleaned_and_cut() {
    let mut session = Session::new("a-b", "1.0.0", Task::Convert, None);
    working(&mut session);
    let text = format!("\\u001b[2J{}", "x".repeat(600));
    let line = format!(r#"{{"type":"error","code":"internal","text":"{text}"}}"#);
    let Ok(Message::Error(note)) = session.read(line.as_bytes()) else {
        panic!();
    };
    let shown = note.text.unwrap();
    assert!(shown.starts_with(" [2Jx") && shown.chars().count() == 500);
}

#[test]
fn a_line_is_bounded_with_its_line_feed() {
    for (length, fits) in [(MAX_LINE - 1, true), (MAX_LINE, false)] {
        let mut session = Session::new("a-b", "1.0.0", Task::Convert, None);
        working(&mut session);
        let mut line = br#"{"type":"done"}"#.to_vec();
        line.resize(length, b' ');
        assert_eq!(session.read(&line).is_ok(), fits, "{length}");
    }
}

fn script(case: &Value) -> String {
    let mut script = match case["job"].as_str() {
        Some("inspect") => String::new(),
        _ => "write out.png 1\n".to_string(),
    };
    for step in case["steps"].as_array().unwrap() {
        if let Some(core) = step["core"].as_str() {
            script += &format!("hear {core}\n");
        } else if let Some(text) = step["unfinished"].as_str() {
            script += &format!("raw {}\n", iqleb_formats::hex(text.as_bytes()));
        } else if let Some(status) = step.get("end") {
            script += &format!("exit {status}\n");
        } else {
            let lines = lines(step);
            if step.get("hex").is_some() || step.get("text").is_some() {
                let line = [&lines[0][..], b"\n"].concat();
                script += &format!("raw {}\n", iqleb_formats::hex(&line));
            } else {
                let line = String::from_utf8(lines[0].clone()).unwrap();
                script += &format!("say {} {line}\n", lines.len());
            }
        }
    }
    script + "hang\n"
}

#[test]
fn a_real_process_gives_the_result_of_every_vector_without_a_program() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let cases: Vec<&Value> = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| case["program"] != true)
        .collect();
    assert!(cases.len() > 120);
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let mut fake = Fake::new(&script(case));
            if case["job"] == "inspect" {
                fake.task = Task::Inspect;
            }
            let found = fake.code();
            (found != case["expect"].as_str().unwrap() || fake.left_behind() != 0)
                .then(|| format!("{}: {found}, not {}", case["name"], case["expect"]))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
