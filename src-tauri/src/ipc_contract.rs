use std::path::Path;

use ts_rs::{Config, TS};

use iqleb_core::archive::{ArchiveInspection, TopLevelEntry};
use iqleb_core::font::{FontInspection, FontMemberInfo, FontTableInfo};
use iqleb_core::rich_content::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticReason,
    DiagnosticSeverity, DocxInspection, FidelityImpact, PdfInspection, PdfTablePreview,
    PdfToDocxFidelity, PdfToDocxStage, PresentationInspection, PreviewBlock, PreviewBlockKind,
    ReasonParam, UnsupportedObjectCount,
};
use iqleb_core::video::Hdr;
use iqleb_core::{
    AudioInspection, AudioTag, CaptionCount, ColumnInfo, ColumnStats, CuePreview,
    DocumentConversionFidelity, DocumentConversionReport, FrameRateInspection, IconFit,
    ImageInspection, Inspection, IqlebError, LeftOut, LeftOutReason, ModelInspection, NoteDetail,
    NoteKind, PdfPagePlacement, PdfPagePlan, PlannedSheet, SplitPlan, StatsGaps, StatsScope,
    StatsSource, SubtitleInspection, UiType, VideoInspection, VideoStreamInspection,
};
use iqleb_formats::{Family, InputFormat, Maturity};

use crate::commands::app_info::{AppInfo, InstallKind};
use crate::commands::batch::BatchFileOutcome;
use crate::commands::convert::{ConvertOutcome, ProgressPayload, ProgressStage};
use crate::commands::convert_plan::{PlanFileStarted, PlanItem};
use crate::commands::estimate_pdf_pages::PdfPageEstimate;
use crate::commands::extras::{ColumnTypeArg, ConvertExtras, ReadAs, SplitArg, Verification};
use crate::commands::inspect::text_reading::{ReadingChoice, ReadingSource, TextReading};
use crate::commands::inspect::DesktopInspection;
use crate::commands::launch_result::LaunchResult;
use crate::commands::options::{
    AudioArgs, DelimitedOutputArgs, DialectArgs, ImageArgs, PdfArgs, VideoArgs,
};
use crate::commands::plan_folder::{FileSkip, FolderPlan, PathKind, PlannedFile};
use crate::commands::plan_output::PlanMode;
use crate::commands::video_plan::{PlannedStream, VideoPlan, VideoPlanWarning};
use crate::error::{AppError, AppErrorKind};
use crate::finder_menu::{FinderMenu, FinderMenuState};
use crate::history::{HistoryEntry, HistoryError, HistoryStatus};
use crate::inputs::mirror::MirrorArgs;
use crate::inputs::saving::{ExistingRule, PlannedOutput, SavingArgs};
use crate::publish::CheckLevel;
use crate::settings::{IslandWidth, LIST_WIDTH, PANEL_WIDTH, SETTINGS_KEPT_ASIDE_FIELD};
use crate::{TAURI_COMMANDS, TAURI_EVENTS};

const HEADER: &str = "\
// AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-ipc-contract`.
//
// The desktop IPC contract: Tauri command/event names, the numeric constants
// a few controls are bounded by, every engine and desktop error kind, the note
// kinds that are a loss, and the DTOs the webview and this crate's commands
// exchange — rendered from their Rust definitions via ts-rs. See
// src-tauri/src/ipc_contract.rs.";

pub fn render() -> String {
    let cfg = Config::new().with_large_int("number");

    let mut out = String::from(HEADER);
    out.push_str("\n\n");

    out.push_str("// Tauri command names — `tauri::generate_handler!` in lib.rs.\n");
    for command in TAURI_COMMANDS {
        out.push_str(&const_line("COMMAND", command));
    }
    out.push('\n');

    out.push_str("// Tauri event names — the `app.emit(...)` calls in src-tauri/src.\n");
    for event in TAURI_EVENTS {
        out.push_str(&const_line("EVENT", event));
    }
    out.push('\n');

    out.push_str("// Fields load_settings adds to the saved settings — settings.rs.\n");
    out.push_str(&format!(
        "export const SETTINGS_KEPT_ASIDE_FIELD = {};\n\n",
        ts_string(SETTINGS_KEPT_ASIDE_FIELD)
    ));

    out.push_str("// Side island widths in CSS px, as settings.json stores them — settings.rs.\n");
    out.push_str(&island_width_line("LIST_WIDTH", &LIST_WIDTH));
    out.push_str(&island_width_line("PANEL_WIDTH", &PANEL_WIDTH));
    out.push('\n');

    out.push_str(
        "// Shared bounds — core/src/format.rs, core/src/convert.rs, core/src/fanout.rs.\n",
    );
    out.push_str(&format!(
        "export const MIN_ZSTD_LEVEL = {};\n\
         export const MAX_ZSTD_LEVEL = {};\n\
         export const DEFAULT_ZSTD_LEVEL = {};\n\
         export const MIN_ROW_GROUP_SIZE = {};\n\
         export const MAX_ROW_GROUP_SIZE = {};\n\
         export const DEFAULT_ROW_GROUP_SIZE = {};\n\
         export const MIN_IMAGE_QUALITY = {};\n\
         export const MAX_IMAGE_QUALITY = {};\n\
         export const DEFAULT_IMAGE_QUALITY = {};\n\
         export const MAX_FANOUT_OUTPUTS = {};\n\
         export const MAX_PDF_MARGIN_MM = {};\n",
        iqleb_core::MIN_ZSTD_LEVEL,
        iqleb_core::MAX_ZSTD_LEVEL,
        iqleb_core::DEFAULT_ZSTD_LEVEL,
        iqleb_core::MIN_ROW_GROUP_SIZE,
        iqleb_core::MAX_ROW_GROUP_SIZE,
        iqleb_core::DEFAULT_ROW_GROUP_SIZE,
        iqleb_core::MIN_IMAGE_QUALITY,
        iqleb_core::MAX_IMAGE_QUALITY,
        iqleb_core::DEFAULT_IMAGE_QUALITY,
        iqleb_core::MAX_FANOUT_OUTPUTS,
        iqleb_core::MAX_PDF_MARGIN_MM,
    ));
    out.push('\n');

    out.push_str("export const ERROR_KINDS = [\n");
    for kind in error_kinds() {
        out.push_str(&format!("  {},\n", ts_string(kind)));
    }
    out.push_str("] as const;\n\nexport type ErrorKind = (typeof ERROR_KINDS)[number];\n\n");

    out.push_str("export const LOSS_NOTE_KINDS: readonly NoteKind[] = [\n");
    for kind in note_kinds(&cfg).into_iter().filter(|kind| kind.is_loss()) {
        out.push_str(&format!("  {},\n", ts_string(&kind.code())));
    }
    out.push_str("];\n\n");

    for decl in [
        Family::decl(&cfg),
        Maturity::decl(&cfg),
        InputFormat::decl(&cfg),
        UiType::decl(&cfg),
        ColumnInfo::decl(&cfg),
        ColumnStats::decl(&cfg),
        StatsSource::decl(&cfg),
        StatsScope::decl(&cfg),
        StatsGaps::decl(&cfg),
        LeftOut::decl(&cfg),
        LeftOutReason::decl(&cfg),
        ImageInspection::decl(&cfg),
        IconFit::decl(&cfg),
        AudioTag::decl(&cfg),
        AudioInspection::decl(&cfg),
        CuePreview::decl(&cfg),
        SubtitleInspection::decl(&cfg),
        CaptionCount::decl(&cfg),
        TopLevelEntry::decl(&cfg),
        ArchiveInspection::decl(&cfg),
        Hdr::decl(&cfg),
        FrameRateInspection::decl(&cfg),
        VideoStreamInspection::decl(&cfg),
        VideoInspection::decl(&cfg),
        FontTableInfo::decl(&cfg),
        FontMemberInfo::decl(&cfg),
        FontInspection::decl(&cfg),
        DocxInspection::decl(&cfg),
        PdfTablePreview::decl(&cfg),
        PdfInspection::decl(&cfg),
        UnsupportedObjectCount::decl(&cfg),
        PresentationInspection::decl(&cfg),
        DiagnosticCode::decl(&cfg),
        DiagnosticSeverity::decl(&cfg),
        DiagnosticAction::decl(&cfg),
        FidelityImpact::decl(&cfg),
        DiagnosticLocation::decl(&cfg),
        ReasonParam::decl(&cfg),
        DiagnosticReason::decl(&cfg),
        Diagnostic::decl(&cfg),
        ModelInspection::decl(&cfg),
        Inspection::decl(&cfg),
        NoteKind::decl(&cfg),
        NoteDetail::decl(&cfg),
        PreviewBlockKind::decl(&cfg),
        PreviewBlock::decl(&cfg),
        ReadingSource::decl(&cfg),
        ReadingChoice::decl(&cfg),
        TextReading::decl(&cfg),
        DesktopInspection::decl(&cfg),
        PdfToDocxStage::decl(&cfg),
        PdfToDocxFidelity::decl(&cfg),
        DocumentConversionFidelity::decl(&cfg),
        DocumentConversionReport::decl(&cfg),
        CheckLevel::decl(&cfg),
        ConvertOutcome::decl(&cfg),
        ProgressStage::decl(&cfg),
        ProgressPayload::decl(&cfg),
        BatchFileOutcome::decl(&cfg),
        PlanFileStarted::decl(&cfg),
        AppError::decl(&cfg),
        LaunchResult::decl(&cfg),
        DialectArgs::decl(&cfg),
        ImageArgs::decl(&cfg),
        PdfArgs::decl(&cfg),
        PdfPageEstimate::decl(&cfg),
        PdfPagePlacement::decl(&cfg),
        PdfPagePlan::decl(&cfg),
        AudioArgs::decl(&cfg),
        VideoArgs::decl(&cfg),
        PlannedStream::decl(&cfg),
        VideoPlanWarning::decl(&cfg),
        VideoPlan::decl(&cfg),
        DelimitedOutputArgs::decl(&cfg),
        Verification::decl(&cfg),
        ReadAs::decl(&cfg),
        ColumnTypeArg::decl(&cfg),
        ExistingRule::decl(&cfg),
        SavingArgs::decl(&cfg),
        PlannedOutput::decl(&cfg),
        PlanMode::decl(&cfg),
        FileSkip::decl(&cfg),
        PlannedFile::decl(&cfg),
        FolderPlan::decl(&cfg),
        PathKind::decl(&cfg),
        PlanItem::decl(&cfg),
        MirrorArgs::decl(&cfg),
        SplitArg::decl(&cfg),
        ConvertExtras::decl(&cfg),
        PlannedSheet::decl(&cfg),
        SplitPlan::decl(&cfg),
        InstallKind::decl(&cfg),
        AppInfo::decl(&cfg),
        HistoryStatus::decl(&cfg),
        HistoryError::decl(&cfg),
        HistoryEntry::decl(&cfg),
        FinderMenuState::decl(&cfg),
        FinderMenu::decl(&cfg),
    ] {
        out.push_str("export ");
        out.push_str(&decl);
        out.push_str("\n\n");
    }

    out
}

fn error_kinds() -> Vec<&'static str> {
    let mut kinds: Vec<_> = IqlebError::KINDS
        .iter()
        .chain(AppErrorKind::ALL)
        .copied()
        .collect();
    kinds.sort_unstable();
    kinds
}

fn note_kinds(cfg: &Config) -> Vec<NoteKind> {
    let listed = NoteKind::inline(cfg).replace('|', ",");
    serde_json::from_str(&format!("[{listed}]")).expect("every note kind reads back")
}

fn island_width_line(name: &str, width: &IslandWidth) -> String {
    format!(
        "export const {} = {{ field: {}, min: {}, max: {}, default: {} }} as const;\n",
        name,
        ts_string(width.field),
        width.min,
        width.max,
        width.default
    )
}

fn const_line(tag: &str, wire_name: &str) -> String {
    format!(
        "export const {}_{} = {};\n",
        tag,
        wire_name.replace('-', "_").to_uppercase(),
        ts_string(wire_name)
    )
}

fn ts_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn same_content(a: &str, b: &str) -> bool {
    fn normalize(s: &str) -> String {
        s.replace("\r\n", "\n")
    }
    normalize(a) == normalize(b)
}

pub fn check_stale(path: &Path, rendered: &str) -> Result<(), String> {
    let existing = std::fs::read_to_string(path).map_err(|_| {
        format!(
            "{} is missing — run `cargo xtask gen-ipc-contract` and commit it",
            path.display()
        )
    })?;
    if same_content(&existing, rendered) {
        println!("{} is up to date", path.display());
        Ok(())
    } else {
        Err(format!(
            "{} has drifted from the Rust IPC contract — run `cargo xtask \
             gen-ipc-contract` and commit the result",
            path.display()
        ))
    }
}

#[cfg(test)]
mod tests;
