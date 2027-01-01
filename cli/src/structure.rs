use clap::Parser;
use iqleb_cli::{Cli, Command};
use iqleb_core::{inspect, inspect_writer, Family, Inspection};
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::ExitCode;

const WORDS: &str = include_str!("structure.txt");

pub(crate) fn requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    args.next().is_some_and(|arg| arg == "inspect")
        && args
            .take_while(|arg| arg != "--")
            .any(|arg| arg == "--structure" || arg.as_encoded_bytes().starts_with(b"--structure="))
}

pub(crate) fn run() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {}));
    if let Ok(Some(report)) = std::panic::catch_unwind(report) {
        if std::io::stdout()
            .lock()
            .write_all(report.as_bytes())
            .is_ok()
        {
            return ExitCode::SUCCESS;
        }
    }
    let _ = writeln!(std::io::stderr().lock(), "inspection failed");
    ExitCode::FAILURE
}

fn report() -> Option<String> {
    let Command::Inspect {
        input,
        structure: true,
        ..
    } = Cli::try_parse().ok()?.command
    else {
        return None;
    };
    if std::env::args_os().len() != 4 || input.as_os_str() == "-" || !input.is_file() {
        return None;
    }
    iqleb_core::share_arena_under_address_space_limit();
    if iqleb_core::invalid_tuning_environment().is_some() {
        return None;
    }
    let info = inspect(&input, None).ok()?;
    render(&info, inspect_writer(&input, info.format))
}

fn render(info: &Inspection, writer: Option<&'static str>) -> Option<String> {
    let system = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        "linux" => "linux",
        _ => "unknown",
    };
    let writer = writer.unwrap_or("unknown");
    let version = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let format = format!("{:?}", info.format).to_ascii_lowercase();
    let mut report = format!(
        "Iqleb {version} {minor} {patch}\nsystem {system}\nformat {format}\nwriter {writer} 1\n"
    );
    counts(&mut report, info).ok()?;
    report
        .split_ascii_whitespace()
        .all(|word| {
            word.bytes().all(|b| b.is_ascii_digit())
                || WORDS
                    .split_ascii_whitespace()
                    .any(|allowed| word == allowed)
        })
        .then_some(report)
}

fn counts(report: &mut String, info: &Inspection) -> std::fmt::Result {
    if info.family == Family::Tabular {
        writeln!(report, "columns {}", info.columns.len())?;
        if let Some(rows) = info.row_count {
            writeln!(report, "rows {rows}")?;
        }
        writeln!(report, "sheets {}", info.sheet_names.len())?;
        writeln!(
            report,
            "unknown {}",
            info.columns.len() + info.sheet_names.len()
        )?;
    }
    if let Some(doc) = &info.document {
        writeln!(
            report,
            "paragraphs {} tables {} pictures {} links {}",
            doc.paragraphs, doc.tables, doc.images, doc.hyperlinks
        )?;
    }
    if let Some(pdf) = &info.pdf {
        writeln!(
            report,
            "pages {} tables {} pictures {}",
            pdf.pages, pdf.tables, pdf.images
        )?;
    }
    if let Some(deck) = &info.presentation {
        writeln!(
            report,
            "slides {} shapes {} tables {} pictures {}",
            deck.slides, deck.shapes, deck.tables, deck.pictures
        )?;
        writeln!(report, "fonts unknown {}", deck.fonts.len())?;
    }
    if let Some(image) = &info.image {
        writeln!(
            report,
            "frames {} width {} height {}",
            image.frames, image.width, image.height
        )?;
    }
    if let Some(audio) = &info.audio {
        writeln!(
            report,
            "channels {} tags {}",
            audio.channels, audio.tag_count
        )?;
    }
    if let Some(video) = &info.video {
        writeln!(
            report,
            "streams {} chapters {} tags {}",
            video.streams.len(),
            video.chapter_count,
            video.metadata_count
        )?;
    }
    if let Some(subtitle) = &info.subtitle {
        writeln!(report, "cues {}", subtitle.cues)?;
    }
    if let Some(archive) = &info.archive {
        writeln!(
            report,
            "entries unknown {} files {} directories {}",
            archive.entries, archive.files, archive.directories
        )?;
    }
    if let Some(font) = &info.font {
        writeln!(report, "tables {}", font.tables.len())?;
        if let Some(glyphs) = font.glyph_count {
            writeln!(report, "glyphs {glyphs}")?;
        }
    }
    if let Some(model) = &info.model {
        writeln!(
            report,
            "vertices {} triangles {} objects {} groups {} materials {}",
            model.vertices, model.triangles, model.objects, model.groups, model.materials
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
