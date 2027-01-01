#![forbid(unsafe_code)]

mod addon;
mod addons;
mod app;
mod batch;
mod combine;
mod convert;
mod existing;
mod fanout;
mod formats;
mod inputs;
mod inspect;
mod maturity;
mod options;
mod output;
mod piping;
mod plan;
mod refine;
mod single;
mod structure;
mod verify_level;
mod video_status;

fn main() -> std::process::ExitCode {
    app::main()
}
