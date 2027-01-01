use iqleb_addons::{clean, Json};
use serde::Serialize;

pub const MAX_LINE: usize = 65_536;
const MAX_MESSAGES: u32 = 10_000;
const MAX_NOTES: u32 = 64;
pub(crate) const MAX_RUNS: u32 = 8;
const MAX_ARGS: usize = 256;
const MAX_STREAMS: usize = 64;
const MAX_TEXT: usize = 500;
const MAX_NAME: usize = 80;
const NOTE_CODES: [&str; 11] = [
    "animation-dropped",
    "bit-depth-reduced",
    "channels-mixed",
    "color-profile-dropped",
    "lossy-encode",
    "metadata-dropped",
    "resampled",
    "stream-dropped",
    "tags-dropped",
    "transparency-flattened",
    "other",
];
const ERROR_CODES: [&str; 6] = [
    "invalid-data",
    "unsupported-content",
    "needs-memory",
    "limit-exceeded",
    "program-missing-feature",
    "internal",
];
const STREAM_KINDS: [&str; 4] = ["image", "audio", "video", "other"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Convert,
    Inspect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub code: &'static str,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    pub kind: &'static str,
    pub codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
    pub duration_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Hello,
    Progress(f64),
    Note(Note),
    Run(Vec<String>),
    Done,
    Inspected {
        container: String,
        streams: Vec<Stream>,
    },
    Error(Note),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation(pub &'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Greeting,
    Working,
    Running,
    Finished,
}

pub struct Session<'a> {
    id: &'a str,
    version: &'a str,
    task: Task,
    program_input: Option<&'a str>,
    state: State,
    messages: u32,
    notes: u32,
    runs: u32,
    fraction: f64,
}

type Checked<T> = Result<T, Violation>;

fn refuse<T>(reason: &'static str) -> Checked<T> {
    Err(Violation(reason))
}

impl<'a> Session<'a> {
    pub fn new(id: &'a str, version: &'a str, task: Task, program_input: Option<&'a str>) -> Self {
        Session {
            id,
            version,
            task,
            program_input,
            state: State::Greeting,
            messages: 0,
            notes: 0,
            runs: 0,
            fraction: 0.0,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.state == State::Finished
    }

    pub fn program_ended(&mut self) -> u32 {
        self.state = State::Working;
        self.runs
    }

    pub fn read(&mut self, line: &[u8]) -> Checked<Message> {
        if line.len() >= MAX_LINE {
            return refuse("a line is too long");
        }
        self.messages += 1;
        if self.messages > MAX_MESSAGES {
            return refuse("it sent too many messages");
        }
        let Ok(message) = Json::parse(line) else {
            return refuse("a line is not one JSON object");
        };
        let Some(kind) = message.get("type").and_then(Json::text) else {
            return refuse("a message has no type");
        };
        let allowed = match kind {
            "hello" => self.state == State::Greeting,
            "progress" | "note" => matches!(self.state, State::Working | State::Running),
            "run" | "error" => self.state == State::Working,
            "done" => self.state == State::Working && self.task == Task::Convert,
            "inspected" => self.state == State::Working && self.task == Task::Inspect,
            _ => return refuse("a message has an unknown type"),
        };
        if !allowed {
            return refuse("a message is out of order");
        }
        match kind {
            "hello" => self.hello(&message),
            "progress" => self.progress(&message),
            "note" => {
                self.notes += 1;
                if self.notes > MAX_NOTES {
                    return refuse("it sent too many notes");
                }
                Ok(Message::Note(coded(&message, &NOTE_CODES)?))
            }
            "run" => self.run(&message),
            "error" => {
                self.state = State::Finished;
                Ok(Message::Error(coded(&message, &ERROR_CODES)?))
            }
            "done" => {
                self.state = State::Finished;
                Ok(Message::Done)
            }
            _ => {
                self.state = State::Finished;
                inspected(&message)
            }
        }
    }

    fn hello(&mut self, message: &Json) -> Checked<Message> {
        if message.get("protocol").and_then(Json::whole) != Some(1) {
            return refuse("its hello names another protocol version");
        }
        let is = |key: &str, value: &str| message.get(key).and_then(Json::text) == Some(value);
        if !is("id", self.id) || !is("version", self.version) {
            return refuse("its hello names another add-on than the manifest");
        }
        if let Some(features) = message.get("features") {
            let texts = features
                .list()
                .is_some_and(|items| items.iter().all(|item| item.text().is_some()));
            if !texts {
                return refuse("its hello has features that are not texts");
            }
        }
        self.state = State::Working;
        Ok(Message::Hello)
    }

    fn progress(&mut self, message: &Json) -> Checked<Message> {
        let Some(fraction) = message.get("fraction").and_then(Json::number) else {
            return refuse("a progress message has no number");
        };
        self.fraction = self.fraction.max(fraction.clamp(0.0, 1.0));
        Ok(Message::Progress(self.fraction))
    }

    fn run(&mut self, message: &Json) -> Checked<Message> {
        let Some(input) = self.program_input else {
            return refuse("it asked to run a program its manifest does not name");
        };
        self.runs += 1;
        if self.runs > MAX_RUNS {
            return refuse("it asked to run its program too often");
        }
        let args: Option<Vec<String>> = message
            .get("args")
            .and_then(Json::list)
            .filter(|args| args.len() <= MAX_ARGS)
            .and_then(|args| {
                args.iter()
                    .map(|arg| arg.text().map(str::to_owned))
                    .collect()
            });
        let Some(args) = args else {
            return refuse("a run message has no list of at most 256 texts");
        };
        if !args.iter().all(|arg| is_allowed_argument(arg, input)) {
            return refuse("a run message has an argument that is not allowed");
        }
        self.state = State::Running;
        Ok(Message::Run(args))
    }
}

fn is_allowed_argument(argument: &str, input: &str) -> bool {
    argument == input || (!argument.contains(['/', '\\', '\0']) && argument != "..")
}

fn one_of(value: Option<&Json>, codes: &[&'static str]) -> Option<&'static str> {
    let text = value?.text()?;
    codes.iter().find(|code| **code == text).copied()
}

fn coded(message: &Json, codes: &[&'static str]) -> Checked<Note> {
    let Some(code) = one_of(message.get("code"), codes) else {
        return refuse("a message has an unknown code");
    };
    let text = match message.get("text") {
        None => None,
        Some(value) => match value.text() {
            Some(text) => Some(clean(text).chars().take(MAX_TEXT).collect::<String>())
                .filter(|text| !text.trim().is_empty()),
            None => return refuse("a message has a text that is not text"),
        },
    };
    Ok(Note { code, text })
}

fn name(value: &Json) -> Checked<String> {
    match value.text() {
        Some(text) if text.chars().count() <= MAX_NAME && !clean(text).trim().is_empty() => {
            Ok(clean(text))
        }
        _ => refuse("a name in inspected is not text of 1 to 80 characters"),
    }
}

fn inspected(message: &Json) -> Checked<Message> {
    let Some(container) = message.get("container") else {
        return refuse("inspected has no container");
    };
    let container = name(container)?;
    let streams = match message.get("streams").and_then(Json::list) {
        Some(items) if items.len() <= MAX_STREAMS => items,
        _ => return refuse("inspected has no list of at most 64 streams"),
    };
    Ok(Message::Inspected {
        container,
        streams: streams.iter().map(stream).collect::<Checked<_>>()?,
    })
}

fn stream(value: &Json) -> Checked<Stream> {
    let Some(kind) = one_of(value.get("kind"), &STREAM_KINDS) else {
        return refuse("a stream has no known kind");
    };
    let number = |key: &str| match value.get(key) {
        None => Ok(None),
        Some(number) => match number.whole().and_then(|number| u32::try_from(number).ok()) {
            Some(number) => Ok(Some(number)),
            None => refuse("a number of a stream is outside its bounds"),
        },
    };
    Ok(Stream {
        kind,
        codec: value.get("codec").map(name).transpose()?,
        width: number("width")?,
        height: number("height")?,
        channels: number("channels")?,
        sample_rate: number("sampleRate")?,
        duration_ms: number("durationMs")?,
    })
}
