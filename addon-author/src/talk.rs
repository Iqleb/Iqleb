use std::io::{BufRead, BufReader, Read, Write};
use std::process::ExitCode;
use std::sync::mpsc::{channel, Receiver, Sender};

use crate::{
    ErrorCode, FromCore, Input, Inspected, Limits, NoteCode, Options, Output, Ran, ToCore,
};

const MAX_LINE: u64 = 1 << 20;
const LONGEST_TEXT: usize = 500;
const SMALLEST_STEP: f64 = 0.001;

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub task: Task,
    pub input: Input,
    pub limits: Limits,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Convert { output: Output, options: Options },
    Inspect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Done,
    Inspected(Inspected),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: ErrorCode,
    pub text: Option<String>,
}

impl Refusal {
    pub fn new(code: ErrorCode, text: impl Into<String>) -> Self {
        Refusal {
            code,
            text: Some(text.into()),
        }
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        Refusal::new(ErrorCode::Internal, error.to_string())
    }
}

pub struct Talk {
    heard: Receiver<FromCore>,
    reached: f64,
}

impl Talk {
    pub fn progress(&mut self, fraction: f64) {
        let fraction = fraction.min(1.0);
        if fraction >= self.reached + SMALLEST_STEP {
            self.reached = fraction;
            say(&ToCore::Progress { fraction });
        }
    }

    pub fn note(&mut self, code: NoteCode, text: impl Into<String>) {
        let text = Some(shortened(text.into()));
        say(&ToCore::Note { code, text });
    }

    pub fn run(&mut self, args: Vec<String>) -> Ran {
        say(&ToCore::Run { args });
        match self.hear() {
            FromCore::Ran(ran) => ran,
            _ => stop(),
        }
    }

    fn hear(&self) -> FromCore {
        self.heard.recv().unwrap_or_else(|_| stop())
    }
}

fn shortened(text: String) -> String {
    text.chars().take(LONGEST_TEXT).collect()
}

fn stop() -> ! {
    std::process::exit(1)
}

fn say(message: &ToCore) {
    let line = serde_json::to_string(message).unwrap_or_else(|_| stop());
    let mut output = std::io::stdout().lock();
    if writeln!(output, "{line}")
        .and_then(|()| output.flush())
        .is_err()
    {
        stop();
    }
}

fn listen(heard: Sender<FromCore>) {
    let mut input = BufReader::new(std::io::stdin());
    loop {
        let mut line = Vec::new();
        match (&mut input).take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) => {}
            Err(_) => stop(),
        }
        match FromCore::read(&line) {
            Ok(FromCore::Cancel) | Err(_) => stop(),
            Ok(message) => {
                if heard.send(message).is_err() {
                    return;
                }
            }
        }
    }
}

pub fn serve(
    id: &str,
    version: &str,
    work: impl FnOnce(&Job, &mut Talk) -> Result<Answer, Refusal>,
) -> ExitCode {
    let (send, heard) = channel();
    std::thread::spawn(move || listen(send));
    let mut talk = Talk {
        heard,
        reached: 0.0,
    };
    match talk.hear() {
        FromCore::Hello { protocol, .. } if protocol.contains(&1) => {}
        _ => stop(),
    }
    say(&ToCore::Hello {
        protocol: 1,
        id: id.to_string(),
        version: version.to_string(),
    });
    let job = match talk.hear() {
        FromCore::Convert(job) => Job {
            task: Task::Convert {
                output: job.output,
                options: job.options,
            },
            input: job.input,
            limits: job.limits,
        },
        FromCore::Inspect { input, limits, .. } => Job {
            task: Task::Inspect,
            input,
            limits,
        },
        _ => stop(),
    };
    say(&match work(&job, &mut talk) {
        Ok(Answer::Done) => ToCore::Done,
        Ok(Answer::Inspected(found)) => ToCore::Inspected(found),
        Err(Refusal { code, text }) => ToCore::Error {
            code,
            text: text.map(shortened),
        },
    });
    ExitCode::SUCCESS
}
