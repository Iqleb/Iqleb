use super::*;

pub(super) fn relabel_staged(text: &str, staged: Option<&Path>) -> String {
    let Some(staged) = staged else {
        return text.to_string();
    };
    let path = staged.display().to_string();
    let text = text
        .replace(&format!("'{path}'"), "standard input")
        .replace(&path, "standard input")
        .replace(
            "The file looks like JSON Lines (one JSON object per line); name it .jsonl or .ndjson to read it",
            "The input looks like JSON Lines (one JSON object per line); pass --from jsonl to read it",
        )
        .replace(
            "; if this is a complete JSON array, name it .json to read it",
            "; if this is a complete JSON array, pass --from json to read it",
        )
        .replace(
            "If this is delimited text, name it .csv, .tsv or .psv",
            "If this is delimited text, pass --from csv, tsv or psv",
        );
    if let Some(stem) = staged.file_stem().and_then(|stem| stem.to_str()) {
        let sidecar = format!("'{stem}.");
        if text.contains(&sidecar) {
            let text = text.replace(&sidecar, "'<name>.");
            return format!("{text}; pass the file as a path instead of standard input");
        }
    }
    if let Some((found, _)) = text.split_once("; give the file the suffix ") {
        return format!("{found}; decompress it first");
    }
    match text.split_once("; rename it to ") {
        Some((found, extensions)) => {
            format!("{found}; pass --from {}", extensions.replace('.', ""))
        }
        None => text,
    }
}

pub(super) fn relabel_report_notes(report: &mut ConvertReport, staged: Option<&Path>) {
    if staged.is_none() {
        return;
    }
    for note in &mut report.notes {
        *note = relabel_staged(note, staged).replace(
            " or --page all for every frame on the command line",
            " on the command line",
        );
    }
}

pub(super) fn streams_to_stdout(format: InputFormat, to: OutputFormat) -> bool {
    matches!(
        to,
        OutputFormat::Csv
            | OutputFormat::Tsv
            | OutputFormat::Psv
            | OutputFormat::DelimitedText
            | OutputFormat::Json
            | OutputFormat::Jsonl
            | OutputFormat::PlainText
    ) || (to == OutputFormat::Markdown && format.family() == iqleb_core::Family::Tabular)
        || (to == OutputFormat::Markdown
            && matches!(
                format,
                InputFormat::Docx
                    | InputFormat::PlainText
                    | InputFormat::Html
                    | InputFormat::Asciidoc
                    | InputFormat::Rst
                    | InputFormat::Epub
                    | InputFormat::Fb2
                    | InputFormat::Odt
                    | InputFormat::Rtf
                    | InputFormat::Rtfd
                    | InputFormat::TextClipping
                    | InputFormat::Ipynb
                    | InputFormat::Eml
                    | InputFormat::Mbox
            ))
        || (to == OutputFormat::Html
            && matches!(
                format,
                InputFormat::Docx
                    | InputFormat::Markdown
                    | InputFormat::PlainText
                    | InputFormat::Asciidoc
                    | InputFormat::Rst
                    | InputFormat::Ipynb
                    | InputFormat::Eml
                    | InputFormat::Mbox
            ))
}
