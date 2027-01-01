use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iqleb_core::{
    allowed_outputs, convert_with_cancellation, ConversionCancellation, ConvertOptions,
    ConvertReport, InputFormat, IqlebError, OutputFormat,
};
use tempfile::TempDir;

#[path = "cancellation_cleanup/audio.rs"]
mod audio;
#[path = "cancellation_cleanup/captions_and_archives.rs"]
mod captions_and_archives;
#[path = "cancellation_cleanup/documents_and_decks.rs"]
mod documents_and_decks;
#[path = "cancellation_cleanup/fonts_and_models.rs"]
mod fonts_and_models;
#[path = "cancellation_cleanup/geodata_and_contacts.rs"]
mod geodata_and_contacts;
#[path = "cancellation_cleanup/images.rs"]
mod images;
#[path = "cancellation_cleanup/spreadsheets.rs"]
mod spreadsheets;
#[path = "cancellation_cleanup/tabular_columnar.rs"]
mod tabular_columnar;
#[path = "cancellation_cleanup/tabular_text.rs"]
mod tabular_text;
#[path = "cancellation_cleanup/video.rs"]
mod video;

const KEPT: &[u8] = b"the destination the user already had";

type Files = BTreeMap<String, Vec<u8>>;

fn files_in(dir: &Path) -> Files {
    std::fs::read_dir(dir)
        .expect("read a directory")
        .map(|entry| {
            let entry = entry.expect("read a directory entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = if entry.path().is_dir() {
                Vec::new()
            } else {
                std::fs::read(entry.path()).expect("read a file")
            };
            (name, bytes)
        })
        .collect()
}

struct Destination {
    dir: TempDir,
    path: PathBuf,
    before: Files,
}

impl Destination {
    fn new(to: OutputFormat, existing: bool) -> Self {
        let dir = TempDir::new().expect("an output directory");
        let path = dir.path().join(format!("out.{}", to.extension()));
        if existing {
            std::fs::write(&path, KEPT).expect("write the existing destination");
        }
        let before = files_in(dir.path());
        Self { dir, path, before }
    }

    fn assert_untouched(&self, route: &str) {
        let after = files_in(self.dir.path());
        assert_eq!(
            after.keys().collect::<Vec<_>>(),
            self.before.keys().collect::<Vec<_>>(),
            "{route}: the output directory gained or lost files"
        );
        assert!(
            after == self.before,
            "{route}: the existing destination was modified"
        );
    }

    fn assert_only_output(&self, route: &str) {
        assert_eq!(
            files_in(self.dir.path()).into_keys().collect::<Vec<_>>(),
            vec![self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()],
            "{route}: a completed conversion leaves exactly its output"
        );
    }
}

fn run(
    input: &Path,
    destination: &Destination,
    options: &ConvertOptions,
    cancel_first: bool,
    cancel_on_progress: bool,
) -> (Result<ConvertReport, IqlebError>, usize) {
    let cancellation = ConversionCancellation::new();
    if cancel_first {
        cancellation.cancel();
    }
    let from_callback = cancellation.clone();
    let mut ticks = 0;
    let result =
        convert_with_cancellation(input, &destination.path, options, &cancellation, |_| {
            ticks += 1;
            if cancel_on_progress {
                from_callback.cancel();
            }
        });
    (result, ticks)
}

fn is_cancellation(input: &Path, error: &IqlebError) -> bool {
    let from_pdf = input
        .extension()
        .is_some_and(|extension| extension == "pdf");
    error.kind() == "cancelled"
        || (from_pdf
            && error.kind() == "document-refused"
            && error
                .fields()
                .iter()
                .any(|(name, value)| *name == "code" && value == "cancelled"))
}

#[derive(Debug, Default)]
struct Sweep {
    routes: usize,
    stopped_by_progress: Vec<OutputFormat>,
    finished_despite_cancel: Vec<OutputFormat>,
    without_progress: Vec<OutputFormat>,
    refused: Vec<OutputFormat>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Refusals {
    Allowed,
    Forbidden,
}

fn sweep_routes(
    input: &Path,
    base: &ConvertOptions,
    targets: &[OutputFormat],
    refusals: Refusals,
) -> Sweep {
    let input_dir = input.parent().expect("the input has a directory");
    let inputs_before = files_in(input_dir);
    let mut sweep = Sweep::default();
    for &to in targets {
        let route = format!("{} to {to:?}", input.display());
        let options = ConvertOptions { to, ..base.clone() };
        let baseline = Destination::new(to, false);
        let refusal = run(input, &baseline, &options, false, false).0.err();
        match &refusal {
            None => baseline.assert_only_output(&route),
            Some(error) => {
                assert!(
                    refusals == Refusals::Allowed,
                    "{route}: the uncancelled conversion failed: {error}"
                );
                baseline.assert_untouched(&route);
                sweep.refused.push(to);
            }
        }

        for existing in [false, true] {
            let destination = Destination::new(to, existing);
            let (result, ticks) = run(input, &destination, &options, true, false);
            let error = result.expect_err(&format!("{route}: a pre-cancelled token was ignored"));
            assert_eq!(error.kind(), "cancelled", "{route}: {error}");
            assert_eq!(
                ticks, 0,
                "{route}: progress was reported after cancellation"
            );
            destination.assert_untouched(&route);

            let destination = Destination::new(to, existing);
            let (result, ticks) = run(input, &destination, &options, false, true);
            match result {
                Err(error) => {
                    destination.assert_untouched(&route);
                    if let Some(refusal) = &refusal {
                        assert!(
                            error.kind() == "cancelled" || error.kind() == refusal.kind(),
                            "{route}: {error}"
                        );
                        continue;
                    }
                    assert!(is_cancellation(input, &error), "{route}: {error}");
                    if existing {
                        sweep.stopped_by_progress.push(to);
                    }
                }
                Ok(_) => {
                    assert!(refusal.is_none(), "{route}: a refused route succeeded");
                    destination.assert_only_output(&route);
                    if existing && ticks > 0 {
                        sweep.finished_despite_cancel.push(to);
                    } else if existing {
                        sweep.without_progress.push(to);
                    }
                }
            }
        }
        sweep.routes += 1;
    }
    assert_eq!(
        files_in(input_dir),
        inputs_before,
        "{}: the input directory changed",
        input.display()
    );
    sweep
}

fn sweep_every_route(input: &Path, base: &ConvertOptions) -> Sweep {
    sweep_offered(input, base, Refusals::Forbidden)
}

fn sweep_offered(input: &Path, base: &ConvertOptions, refusals: Refusals) -> Sweep {
    let format = InputFormat::from_path(input).expect("a recognised input extension");
    let sweep = sweep_routes(input, base, allowed_outputs(format), refusals);
    assert!(
        sweep.routes > sweep.refused.len(),
        "{format:?} converts to nothing"
    );
    sweep
}

fn converted(dir: &Path, source_name: &str, bytes: &[u8], to: OutputFormat) -> PathBuf {
    let source_dir = TempDir::new().expect("a source directory");
    let source = source_dir.path().join(source_name);
    std::fs::write(&source, bytes).expect("write the fixture source");
    let path = dir.join(format!("in.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    iqleb_core::convert(&source, &path, &options, |_| {}).expect("build the fixture");
    path
}

fn fixture_copy(dir: &Path, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let extension = source.extension().expect("a fixture extension");
    let path = dir.join(Path::new("in").with_extension(extension));
    std::fs::copy(&source, &path).expect("copy the fixture");
    path
}
