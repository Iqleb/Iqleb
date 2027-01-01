use serde::Serialize;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    Diagnostic, DiagnosticSeverity, DocxInspection, PdfInspection, PresentationInspection,
};
use iqleb_core::{
    inspect_with, ColumnStats, InputFormat, IqlebError, LeftOutReason, SheetSelector, SplitPlan,
    StatsGaps, StatsScope, StatsSource, TableSplit,
};

use iqleb_cli::CliInputEncoding;

use self::width::{display_width, truncate_to_width};
use crate::options::csv_options;
use crate::output::{diagnostic, display_cell, display_text, group_digits, out, pluralize};

const UNKNOWN_STAT: &str = "—";
const NULL_CELL: &str = "∅";
const LEFT_OUT_CELL: &str = "(left out)";
const DOCUMENT_PREVIEW_CHARS: usize = 240;

pub(crate) struct InspectArgs {
    pub(crate) sheet: Option<String>,
    pub(crate) list_sheets: bool,
    pub(crate) json: bool,
    pub(crate) delimiter: Option<String>,
    pub(crate) quote: Option<String>,
    pub(crate) escape: Option<String>,
    pub(crate) comment: Option<String>,
    pub(crate) no_header: bool,
    pub(crate) all_strings: bool,
    pub(crate) input_encoding: Option<CliInputEncoding>,
    pub(crate) fixed_widths: Option<std::sync::Arc<iqleb_core::FixedWidths>>,
    pub(crate) column_types: Vec<iqleb_cli::column_types::Mapping>,
    pub(crate) split: Option<TableSplit>,
}

fn with_dialect(
    rendered: &str,
    delimiter: Option<u8>,
    encoding: Option<iqleb_core::InputEncoding>,
    plan: Option<&SplitPlan>,
) -> Result<String, serde_json::Error> {
    let mut value: serde_json::Value = serde_json::from_str(rendered)?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "encoding".to_string(),
            encoding.map(iqleb_core::InputEncoding::tag).into(),
        );
        object.insert(
            "delimiter".to_string(),
            delimiter
                .map(|byte| char::from(byte).escape_default().to_string())
                .into(),
        );
        if let Some(plan) = plan {
            object.insert("split".to_string(), serde_json::to_value(plan)?);
        }
    }
    serde_json::to_string_pretty(&value)
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SheetListing {
    pub(crate) schema_version: u32,
    pub(crate) version: u32,
    pub(crate) format: InputFormat,
    pub(crate) count: usize,
    pub(crate) sheets: Vec<SheetEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tables: Option<Vec<SheetEntry>>,
    pub(crate) sheet_names: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SheetEntry {
    pub(crate) index: usize,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) kind: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hidden: bool,
}

pub(crate) fn run(input: PathBuf, args: InspectArgs) -> Result<(), String> {
    if input.as_os_str() == "-" {
        return Err("inspect reads a file path and has no stdin mode; pass a file, or use 'iqleb convert - --from <FORMAT>' to read standard input.".to_string());
    }
    crate::inputs::check_regular_input(&input)?;
    if InputFormat::from_path(&input).is_err() {
        if let Some(missing) = crate::inputs::missing_input(&input) {
            return Err(missing.to_string());
        }
    }
    if let Some(answer) = crate::addon::inspect(&input) {
        return addon::print(&answer?, args.json);
    }
    if args.list_sheets {
        return run_list_sheets(&input, args.json);
    }
    let csv = iqleb_core::CsvOptions {
        column_types: args.column_types,
        fixed_widths: args.fixed_widths,
        ..csv_options(
            args.delimiter,
            args.quote,
            args.escape,
            args.comment,
            args.no_header,
            args.all_strings,
            args.input_encoding,
        )?
    };
    let selector = args
        .sheet
        .map(|value| crate::inputs::parse_selector(&value, std::slice::from_ref(&input)));
    if let Some(selector) = &selector {
        let format = InputFormat::from_path(&input).map_err(|error| error.to_string())?;
        check_selector(&input, format)?;
        if matches!(selector, SheetSelector::All) {
            return Err(all_refusal(format));
        }
        if format.family() == iqleb_core::Family::Image {
            check_frame(&input, selector)?;
        }
    }
    let format = InputFormat::from_path(&input).map_err(|error| error.to_string())?;
    let format = iqleb_core::refine_format(&input, format, &csv).unwrap_or(format);
    iqleb_cli::column_types::refuse_unless_delimited(&input, format, &csv)?;
    for (_, warning) in crate::single::delimiter_warnings(&input, format, &csv) {
        diagnostic(format_args!("{}", display_text(&warning)));
    }
    if args.split.is_some() && format.family() != iqleb_core::Family::Tabular {
        return Err(if format == InputFormat::Pdf {
            "a PDF cannot be split: its tables are already written one to a sheet.".to_string()
        } else {
            format!("{format} input has no table to split.")
        });
    }
    let info = inspect_with(&input, selector.as_ref(), &csv).map_err(|error| error.to_string())?;
    let plan = args
        .split
        .map(|split| split_plan(&input, selector.as_ref(), &csv, &split, args.json))
        .transpose()?;

    for note in &info.notes {
        diagnostic(format_args!("note: {}", display_text(note)));
    }
    if args.json {
        let delimiter = iqleb_core::delimiter_in_use(&input, info.format, &csv)
            .ok()
            .flatten();
        let rendered = iqleb_cli::column_types::inspection_json(&info, &csv.column_types)
            .and_then(|rendered| {
                with_dialect(
                    &rendered,
                    delimiter,
                    iqleb_core::encoding_in_use(&input, info.format, &csv),
                    plan.as_ref(),
                )
            })
            .map_err(|error| format!("could not serialize inspection: {error}"))?;
        out(format_args!("{rendered}"));
        return Ok(());
    }

    out(format_args!("format:  {}", info.format));
    if let Some(image) = &info.image {
        out(format_args!("size:    {}×{}", image.width, image.height));
        out(format_args!("color:   {}", image.color_type));
        if let Some(frame) = &info.inspected_sheet {
            out(format_args!("frame:   {frame}"));
        }
        if image.frames > 1 {
            out(format_args!(
                "frames:  {}",
                group_digits(image.frames as u64)
            ));
        }
        return Ok(());
    }
    if info.family == iqleb_core::Family::Model {
        out(format_args!(
            "model:   read without error; a model has no columns or rows to list"
        ));
        return Ok(());
    }
    if let Some(audio) = &info.audio {
        render_audio(audio);
        return Ok(());
    }
    if let Some(subtitle) = &info.subtitle {
        render_subtitle(subtitle);
        return Ok(());
    }
    if let Some(font) = &info.font {
        render_font(font);
        return Ok(());
    }
    if let Some(archive) = &info.archive {
        render_archive(archive);
        return Ok(());
    }
    if let Some(video) = &info.video {
        render_video(video);
        return Ok(());
    }
    if let Some(document) = &info.document {
        render_document(document, info.format);
        return Ok(());
    }
    if let Some(pdf) = &info.pdf {
        render_pdf(pdf);
        return Ok(());
    }
    if let Some(presentation) = &info.presentation {
        render_presentation(presentation);
        return Ok(());
    }
    if !info.sheet_names.is_empty() {
        out(format_args!(
            "{:<8} {}",
            format!("{}:", sheet_word(info.format)),
            info.sheet_names
                .iter()
                .map(|name| display_cell(name))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if let Some(inspected) = &info.inspected_sheet {
        out(format_args!(
            "{:<8} {}",
            format!("{}:", sheet_word(info.format).trim_end_matches('s')),
            display_cell(inspected)
        ));
    }
    match info.row_count {
        Some(count) => out(format_args!("rows:    {}", group_digits(count))),
        None => out(format_args!(
            "rows:    not counted (inspect reads only the first rows)"
        )),
    }
    out(format_args!("columns: {}", info.columns.len()));
    out(format_args!(
        "stats:   {}",
        stats_summary(&info.stats_scope, info.format)
    ));
    out(format_args!(""));

    let headers = ["name", "type", "nulls", "distinct", "min", "max"];
    let right = [false, false, true, true, false, false];
    let rows: Vec<[String; 6]> = info
        .columns
        .iter()
        .map(|column| {
            let left_out = is_left_out(&info.stats_scope, &column.name);
            [
                display_cell(&column.name),
                column.ui_type.to_string(),
                column
                    .stats
                    .null_count
                    .map(group_digits)
                    .unwrap_or_else(|| UNKNOWN_STAT.to_string()),
                distinct_cell(&column.stats),
                bound_cell(column.stats.min.as_deref(), left_out),
                bound_cell(column.stats.max.as_deref(), left_out),
            ]
        })
        .collect();
    let widths: Vec<usize> = (0..headers.len())
        .map(|index| {
            rows.iter()
                .map(|row| display_width(&row[index]))
                .chain(std::iter::once(display_width(headers[index])))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |cells: &[String]| {
        let mut line = String::new();
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                line.push_str("  ");
            }
            line.push_str(&pad(cell, widths[index], right[index]));
        }
        line.trim_end().to_string()
    };
    let header: Vec<String> = headers.iter().map(|header| header.to_string()).collect();
    let rule: Vec<String> = widths.iter().map(|&width| "-".repeat(width)).collect();
    out(format_args!("  {}", line(&header)));
    out(format_args!("  {}", line(&rule)));
    for row in &rows {
        out(format_args!("  {}", line(row)));
    }

    if !info.sample.is_empty() {
        out(format_args!(""));
        out(format_args!(
            "sample ({}):",
            pluralize(info.sample.len() as u64, "row", "rows")
        ));
        for row in &info.sample {
            let cells: Vec<String> = row
                .iter()
                .map(|cell| {
                    cell.as_deref()
                        .map_or_else(|| NULL_CELL.to_string(), display_value)
                })
                .collect();
            out(format_args!("  {}", cells.join(" | ")));
        }
    }
    if let Some(plan) = &plan {
        render_split(plan);
    }
    Ok(())
}

mod addon;
mod render;
mod selector;
mod sheets;
mod split;
mod stats;
mod width;

use self::render::*;
use self::selector::*;
use self::sheets::*;
use self::split::*;
use self::stats::*;

#[cfg(test)]
mod selector_list_tests;
#[cfg(test)]
mod tests;

fn render_font(font: &iqleb_core::font::FontInspection) {
    out(format_args!(
        "outlines: {}{}",
        font.outlines,
        if font.variable { " (variable)" } else { "" }
    ));
    if let Some(glyphs) = font.glyph_count {
        out(format_args!("glyphs:  {}", group_digits(u64::from(glyphs))));
    }
    if let Some(family) = &font.family {
        out(format_args!("family:  {}", display_cell(family)));
    }
    if let Some(style) = &font.style {
        out(format_args!("style:   {}", display_cell(style)));
    }
    if let Some(license) = &font.license {
        out(format_args!("license: {}", display_cell(license)));
    }
    if let Some(bytes) = font.metadata_bytes {
        out(format_args!(
            "metadata: {}",
            crate::output::human_bytes(bytes)
        ));
    }
    if let Some(bytes) = font.private_bytes {
        out(format_args!(
            "private data: {}",
            crate::output::human_bytes(bytes)
        ));
    }
    out(format_args!(
        "tables:  {}",
        font.tables
            .iter()
            .map(|table| table.tag.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
}

fn render_archive(archive: &iqleb_core::archive::ArchiveInspection) {
    out(format_args!(
        "entries: {} ({} files, {} folders, {} links, {} hard links, {} special)",
        group_digits(archive.entries),
        group_digits(archive.files),
        group_digits(archive.directories),
        group_digits(archive.symlinks),
        group_digits(archive.hardlinks),
        group_digits(archive.special)
    ));
    out(format_args!(
        "size:    {} unpacked",
        crate::output::human_bytes(archive.declared_bytes)
    ));
    if let Some(compressed) = archive.compressed_bytes {
        out(format_args!(
            "packed:  {}",
            crate::output::human_bytes(compressed)
        ));
    }
    out(format_args!("methods: {}", archive.methods.join(", ")));
    if archive.encrypted {
        out(format_args!("encrypted: yes"));
    }
    let more = if archive.top_level_truncated {
        ", …"
    } else {
        ""
    };
    out(format_args!(
        "top:     {}{more}",
        archive
            .top_level
            .iter()
            .map(|name| display_cell(name))
            .collect::<Vec<_>>()
            .join(", ")
    ));
}

fn render_video(video: &iqleb_core::VideoInspection) {
    if let Some(seconds) = video.duration_seconds {
        out(format_args!("length:  {seconds:.3} s"));
    }
    for stream in &video.streams {
        let mut line = format!("stream {}: {} {}", stream.index, stream.kind, stream.codec);
        if let (Some(width), Some(height)) = (stream.width, stream.height) {
            line.push_str(&format!(", {width}×{height}"));
        }
        if let Some(rate) = &stream.frame_rate {
            match (rate.variable, rate.fps) {
                (true, _) => line.push_str(", variable frame rate"),
                (false, Some(fps)) => line.push_str(&format!(", {fps} fps")),
                (false, None) => {}
            }
        }
        if let Some(degrees) = stream.rotation_degrees.filter(|d| *d != 0) {
            line.push_str(&format!(", rotated {degrees}°"));
        }
        if let (Some(rate), Some(channels)) = (stream.sample_rate, stream.channels) {
            line.push_str(&format!(
                ", {} Hz, {channels} channels",
                group_digits(u64::from(rate))
            ));
        }
        if !stream.selected {
            line.push_str(" (left out)");
        } else if !stream.left_out_by.is_empty() {
            line.push_str(&format!(" (left out in {})", stream.left_out_by.join(", ")));
        }
        out(format_args!("{line}"));
    }
    out(format_args!("chapters: {}", video.chapter_count));
    out(format_args!("tags:    {}", video.metadata_count));
    out(format_args!("remux to: {}", video.remux_targets.join(", ")));
}

fn render_audio(audio: &iqleb_core::AudioInspection) {
    out(format_args!("codec:   {}", audio.codec));
    if let Some(seconds) = audio.duration_seconds {
        out(format_args!("length:  {seconds:.3} s"));
    }
    out(format_args!(
        "rate:    {} Hz",
        group_digits(u64::from(audio.sample_rate))
    ));
    out(format_args!("channels: {}", audio.channels));
    if let Some(bits) = audio.bit_depth {
        out(format_args!("bits:    {bits}"));
    }
    if let Some(bitrate) = audio.bitrate_bps {
        out(format_args!(
            "bitrate: {} bit/s",
            group_digits(u64::from(bitrate))
        ));
    }
    out(format_args!("tags:    {}", audio.tag_count));
}

fn render_subtitle(subtitle: &iqleb_core::SubtitleInspection) {
    out(format_args!(
        "cues:     {}",
        group_digits(subtitle.cues as u64)
    ));
    if let (Some(first), Some(last)) = (subtitle.first_ms, subtitle.last_ms) {
        out(format_args!(
            "span:     {} – {}",
            iqleb_core::subtitle::format_timestamp(first),
            iqleb_core::subtitle::format_timestamp(last)
        ));
    }
    let mark = if subtitle.byte_order_mark {
        " with a byte order mark"
    } else {
        ""
    };
    out(format_args!("encoding: {}{mark}", subtitle.encoding));
    for count in &subtitle.markup {
        out(format_args!(
            "markup:   {} {}",
            group_digits(count.count),
            count.label
        ));
    }
    for count in &subtitle.timing {
        out(format_args!(
            "timing:   {} {}",
            pluralize(count.count, "cue", "cues"),
            count.label
        ));
    }
}
