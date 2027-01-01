#[cfg(unix)]
#[path = "../../../addon-runner/tests/fake/input.rs"]
mod input;

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    use std::io::Read;

    use iqleb_addon_author::{
        serve, Answer, ErrorCode, Inspected, Kind, NoteCode, Refusal, Stream, Task,
    };

    serve("example-photo", "1.0.0", |job, talk| {
        let mut bytes = Vec::new();
        input::open(job.input.handle)
            .read_to_end(&mut bytes)
            .map_err(Refusal::internal)?;
        if bytes != b"input" {
            return Err(Refusal::new(ErrorCode::InvalidData, "this is no photo"));
        }
        let Task::Convert { output, .. } = &job.task else {
            return Ok(Answer::Inspected(Inspected {
                container: "HEIF".into(),
                streams: vec![Stream {
                    kind: Kind::Image,
                    codec: None,
                    width: Some(2),
                    height: Some(1),
                    channels: None,
                    sample_rate: None,
                    duration_ms: None,
                }],
            }));
        };
        for step in 0..1_000_000 {
            talk.progress(f64::from(step) / 1_000_000.0);
        }
        talk.progress(f64::NAN);
        talk.note(NoteCode::Other, "long ".repeat(100_000));
        std::thread::sleep(std::time::Duration::from_millis(100));
        talk.note(NoteCode::MetadataDropped, "GPS position");
        let program = std::env::args().next().unwrap_or_default();
        let picture = std::path::Path::new(&program).with_file_name("good.png");
        let picture = std::fs::read(picture).map_err(Refusal::internal)?;
        std::fs::write(&output.name, picture).map_err(Refusal::internal)?;
        Ok(Answer::Done)
    })
}

#[cfg(not(unix))]
fn main() {}
