//! Generates the frontend format matrix from the canonical engine definitions.

use std::path::{Path, PathBuf};

use iqleb_formats::{
    addon_input, allowed_outputs, archive_level_range, audio_target_keeps, caption_target_drops,
    model_target_keeps, routes, usual_target, InputFormat, Maturity, OutputFormat,
    CHOSEN_INPUT_FORMATS, COMPRESSION_EXTENSIONS, DECOMPRESSED_INPUT_EXTENSIONS,
    FAMILY_AVAILABILITY, INPUT_EXTENSIONS, KNOWN_UNSUPPORTED,
};

const USAGE: &str = "\
usage: cargo xtask gen-frontend-formats [--check] [--out <path>]

  --check  Compare src/formats.generated.ts against what the matrix currently
           renders and fail on any difference, without writing anything.
           The fast preflight profile runs this.
  --out    File to (re)write. Default: <repo>/src/formats.generated.ts.

Renders the frontend's format-matrix module from iqleb_formats
(core-formats/src/). The output is deterministic: keys always follow
INPUT_EXTENSIONS / OutputFormat::ALL order, so the file only changes when the
engine's matrix actually changes.";

const HEADER: &str = "\
// AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-frontend-formats`.
// Source of truth: iqleb_formats (core-formats/src/).";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = &crate::repo_root()?;

    let mut check = false;
    let mut out = repo_root.join("src/formats.generated.ts");

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--check" => check = true,
            "--out" => {
                out = PathBuf::from(
                    iter.next()
                        .cloned()
                        .ok_or_else(|| format!("--out needs a value\n{USAGE}"))?,
                );
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }

    let rendered = render();
    if check {
        return check_stale(&out, &rendered);
    }

    std::fs::write(&out, &rendered).map_err(|e| format!("writing {}: {e}", out.display()))?;
    println!("Wrote {}", out.display());
    println!("  INPUT_EXTENSIONS: {}", INPUT_EXTENSIONS.len());
    println!("  COMPRESSION_EXTENSIONS: {}", COMPRESSION_EXTENSIONS.len());
    println!(
        "  DECOMPRESSED_INPUT_EXTENSIONS: {}",
        DECOMPRESSED_INPUT_EXTENSIONS.len()
    );
    println!("  TARGETS rows: {}", distinct_input_formats().len());
    println!("  ALL_TARGETS: {}", OutputFormat::ALL.len());
    println!("Commit the file if it changed.");
    Ok(())
}

pub(crate) fn render() -> String {
    let mut out = String::from(HEADER);
    out.push('\n');

    out.push_str("/** Every extension the engine reads — `iqleb_formats::INPUT_EXTENSIONS`. */\n");
    out.push_str(&list_block("INPUT_EXTENSIONS", INPUT_EXTENSIONS));
    out.push('\n');

    out.push_str(
        "/** Transparent compression wrappers around a text input (§4.1) — the inner\n *  extension picks the format, so `report.csv.gz` reads as CSV. */\n",
    );
    out.push_str(&list_block(
        "COMPRESSION_EXTENSIONS",
        COMPRESSION_EXTENSIONS,
    ));
    out.push('\n');

    out.push_str(
        "/** The only inner extensions a compression wrapper may sit on —\n *  `iqleb_formats::DECOMPRESSED_INPUT_EXTENSIONS`. Every other registered\n *  extension opens its file directly, so `source.parquet.gz` is refused at\n *  input admission rather than handed to a reader that cannot read it. */\n",
    );
    out.push_str(&list_block(
        "DECOMPRESSED_INPUT_EXTENSIONS",
        DECOMPRESSED_INPUT_EXTENSIONS,
    ));
    out.push('\n');

    out.push_str(
        "/** Extension → the `TARGETS` key of its input format, so a batch can reuse\n *  the single-file conversion matrix — `InputFormat::from_extension`. */\n",
    );
    out.push_str(&ext_to_format_block());
    out.push('\n');

    out.push_str(
        "/** Every input format's offered targets, in engine order —\n *  `allowed_outputs(input)` without the targets that need an option no menu\n *  asks for (`OutputFormat::offered_in_menus`), explicit tokens in\n *  `OutputFormat::ALL` order. */\n",
    );
    out.push_str(&targets_block());
    out.push('\n');

    out.push_str(
        "/** Every input format's beta targets — the routes `iqleb_formats::routes`\n *  declares `Maturity::Beta`. The picker and result row badge exactly these;\n *  every other offered route is stable. */\n",
    );
    out.push_str(&beta_targets_block());
    out.push('\n');

    out.push_str(
        "/** Every input format's usual target — `iqleb_formats::usual_target`:\n *  WebVTT for SRT, SRT for WebVTT, MKV for MP4 and MOV,\n *  CSV for a workbook, Excel for other tabular data with a stable route to it,\n *  else the first stable route that leaves the format, else the first beta one.\n *  A beta usual target is named, never preselected. */\n",
    );
    out.push_str(&usual_targets_block());
    out.push('\n');

    out.push_str(
        "/** Formats Iqleb names when it refuses them — `iqleb_formats::KNOWN_UNSUPPORTED`:\n *  extensions no input format registers, the format's name, why it is not\n *  converted and whether an add-on can convert it. */\n",
    );
    out.push_str(&known_unsupported_block());
    out.push('\n');

    out.push_str(
        "/** Every output format, in engine order — `OutputFormat::ALL`. The batch\n *  picker's choices when a selection mixes formats. */\n",
    );
    let all_targets: Vec<&str> = OutputFormat::ALL.iter().map(|o| o.token()).collect();
    out.push_str(&list_block("ALL_TARGETS", &all_targets));
    out.push('\n');

    out.push_str(
        "/** Output token → the engine's human name for a \"convert to X\" menu\n *  item — `OutputFormat::menu_label`. */\n",
    );
    out.push_str(&output_labels_block());
    out.push('\n');

    out.push_str(
        "/** Output token → its family tag — `OutputFormat::family`. The frontend\n *  picks a per-family options panel from this (FTR-1e): the codec and row-group\n *  controls belong to `\"tabular\"`, the quality and lossless controls to\n *  `\"image\"`. Generated rather than hand-listed, so a format added to a family\n *  cannot leave the UI showing the other family's controls. */\n",
    );
    out.push_str(&target_families_block());
    out.push('\n');

    out.push_str(
        "/** Every known content family and whether the authoritative matrix currently\n *  registers it for local input or output. */\n",
    );
    out.push_str(&family_availability_block());
    out.push('\n');

    out.push_str(
        "/** Archive target → the compression levels it accepts and the one it uses\n *  when none is given — `iqleb_formats::archive_level_range`. A target without\n *  a row takes no level. */\n",
    );
    out.push_str(&archive_level_ranges_block());
    out.push('\n');

    out.push_str(
        "/** Audio target → the largest sample size in bits it stores and the tag\n *  fields it holds — `iqleb_formats::audio_target_keeps`. `maxBitDepth` is\n *  that of the default encoding; `compandedMaxBitDepth`, on a target that has\n *  µ-law and A-law encodings, is what those store. */\n",
    );
    out.push_str(&audio_target_keeps_block());
    out.push('\n');

    out.push_str(
        "/** Caption target → the keys of the caption constructs it has no counterpart\n *  for — `iqleb_formats::caption_target_drops`. The keys are those of\n *  `subtitle.markup` in an inspection and of the dropped-construct notes. */\n",
    );
    out.push_str(&caption_target_drops_block());
    out.push('\n');

    out.push_str(
        "/** 3D model target → which parts of a model its writer stores —\n *  `iqleb_formats::model_target_keeps`. A part a target does not keep is named\n *  by a `modelFeaturesDropped` note when the source has it. STL keeps one\n *  normal per triangle, not the normals of the vertices. */\n",
    );
    out.push_str(&model_target_keeps_block());
    out
}

fn model_target_keeps_block() -> String {
    let mut out = String::from(
        "export const MODEL_TARGET_KEEPS: Record<string, { normals: boolean; textureCoordinates: boolean; vertexColours: boolean; groups: boolean; materials: boolean }> = {\n",
    );
    for target in OutputFormat::ALL {
        if let Some(keeps) = model_target_keeps(target) {
            out.push_str(&format!(
                "  {}: {{ normals: {}, textureCoordinates: {}, vertexColours: {}, groups: {}, materials: {} }},\n",
                ts_string(target.token()),
                keeps.normals,
                keeps.texture_coordinates,
                keeps.vertex_colours,
                keeps.groups,
                keeps.materials
            ));
        }
    }
    out.push_str("};\n");
    out
}

fn archive_level_ranges_block() -> String {
    let mut out = String::from(
        "export const ARCHIVE_LEVEL_RANGES: Record<string, { min: number; max: number; default: number }> = {\n",
    );
    for target in OutputFormat::ALL {
        if let Some(range) = archive_level_range(target) {
            out.push_str(&format!(
                "  {}: {{ min: {}, max: {}, default: {} }},\n",
                ts_string(target.token()),
                range.min,
                range.max,
                range.default
            ));
        }
    }
    out.push_str("};\n");
    out
}

fn string_list(items: &[&str]) -> String {
    let items: Vec<String> = items.iter().map(|item| ts_string(item)).collect();
    format!("[{}]", items.join(", "))
}

fn audio_target_keeps_block() -> String {
    let mut out = String::from(
        "export const AUDIO_TARGET_KEEPS: Record<string, { maxBitDepth: number; compandedMaxBitDepth?: number; tags: readonly string[] }> = {\n",
    );
    for target in OutputFormat::ALL {
        if let Some(keeps) = audio_target_keeps(target) {
            let companded = keeps
                .companded_max_bit_depth
                .map(|bits| format!("compandedMaxBitDepth: {bits}, "))
                .unwrap_or_default();
            out.push_str(&format!(
                "  {}: {{ maxBitDepth: {}, {companded}tags: {} }},\n",
                ts_string(target.token()),
                keeps.max_bit_depth,
                string_list(keeps.tags)
            ));
        }
    }
    out.push_str("};\n");
    out
}

fn caption_target_drops_block() -> String {
    let mut out =
        String::from("export const CAPTION_TARGET_DROPS: Record<string, readonly string[]> = {\n");
    for target in OutputFormat::ALL {
        if let Some(drops) = caption_target_drops(target) {
            out.push_str(&format!(
                "  {}: {},\n",
                ts_string(target.token()),
                string_list(&drops)
            ));
        }
    }
    out.push_str("};\n");
    out
}

fn distinct_input_formats() -> Vec<InputFormat> {
    let mut formats = Vec::new();
    for ext in INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(ext)
            .expect("every INPUT_EXTENSIONS entry resolves (held by a core-formats test)");
        if !formats.contains(&format) {
            formats.push(format);
        }
    }
    formats.extend_from_slice(CHOSEN_INPUT_FORMATS);
    formats
}

fn format_key(format: InputFormat) -> String {
    format!("{format:?}").to_lowercase()
}

fn list_block(name: &str, items: &[&str]) -> String {
    let mut out = format!("export const {name}: string[] = [\n");
    for item in items {
        out.push_str(&format!("  {},\n", ts_string(item)));
    }
    out.push_str("];\n");
    out
}

fn ext_to_format_block() -> String {
    let mut out = String::from("export const EXT_TO_FORMAT: Record<string, string> = {\n");
    for ext in INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(ext).expect("registered extension");
        out.push_str(&format!(
            "  {}: {},\n",
            ts_string(ext),
            ts_string(&format_key(format))
        ));
    }
    out.push_str("};\n");
    out
}

fn targets_block() -> String {
    let mut out = String::from("export const TARGETS: Record<string, string[]> = {\n");
    for format in distinct_input_formats() {
        let targets: Vec<String> = allowed_outputs(format)
            .iter()
            .filter(|o| o.offered_in_menus())
            .map(|o| ts_string(o.token()))
            .collect();
        out.push_str(&format!(
            "  {}: [{}],\n",
            ts_string(&format_key(format)),
            targets.join(", ")
        ));
    }
    out.push_str("};\n");
    out
}

fn beta_targets_block() -> String {
    let mut out = String::from("export const BETA_TARGETS: Record<string, string[]> = {\n");
    for format in distinct_input_formats() {
        let targets: Vec<String> = routes(format)
            .iter()
            .filter(|route| route.maturity == Maturity::Beta)
            .map(|route| ts_string(route.output.token()))
            .collect();
        out.push_str(&format!(
            "  {}: [{}],\n",
            ts_string(&format_key(format)),
            targets.join(", ")
        ));
    }
    out.push_str("};\n");
    out
}

fn usual_targets_block() -> String {
    let mut out = String::from(
        "export const USUAL_TARGETS: Record<string, { to: string; beta: boolean }> = {\n",
    );
    for format in distinct_input_formats() {
        if let Some(route) = usual_target(format) {
            out.push_str(&format!(
                "  {}: {{ to: {}, beta: {} }},\n",
                ts_string(&format_key(format)),
                ts_string(route.output.token()),
                route.maturity.is_beta()
            ));
        }
    }
    out.push_str("};\n");
    out
}

fn known_unsupported_block() -> String {
    let mut out = String::from(
        "export type UnsupportedReason = \"patent\" | \"no-specification\" | \"no-qualifying-engine\" | \"would-edit-content\";\nexport const KNOWN_UNSUPPORTED: readonly { extensions: readonly string[]; name: string; reason: UnsupportedReason; addon: boolean }[] = [\n",
    );
    for entry in KNOWN_UNSUPPORTED {
        let extensions: Vec<String> = entry.extensions.iter().map(|ext| ts_string(ext)).collect();
        out.push_str(&format!(
            "  {{ extensions: [{}], name: {}, reason: {}, addon: {} }},\n",
            extensions.join(", "),
            ts_string(entry.name),
            ts_string(entry.reason.id()),
            addon_input(entry.extensions[0]).is_some()
        ));
    }
    out.push_str("];\n");
    out
}

fn output_labels_block() -> String {
    let mut out = String::from("export const OUTPUT_LABELS: Record<string, string> = {\n");
    for format in OutputFormat::ALL {
        out.push_str(&format!(
            "  {}: {},\n",
            ts_string(format.token()),
            ts_string(format.menu_label())
        ));
    }
    out.push_str("};\n");
    out
}

fn target_families_block() -> String {
    let mut out = String::from("export const TARGET_FAMILIES: Record<string, string> = {\n");
    for format in OutputFormat::ALL {
        out.push_str(&format!(
            "  {}: {},\n",
            ts_string(format.token()),
            ts_string(family_tag(format.family()))
        ));
    }
    out.push_str("};\n");
    out
}

pub(crate) fn family_tag(family: iqleb_formats::Family) -> &'static str {
    match family {
        iqleb_formats::Family::Tabular => "tabular",
        iqleb_formats::Family::Image => "image",
        iqleb_formats::Family::Document => "document",
        iqleb_formats::Family::Presentation => "presentation",
        iqleb_formats::Family::Audio => "audio",
        iqleb_formats::Family::Video => "video",
        iqleb_formats::Family::Subtitle => "subtitle",
        iqleb_formats::Family::Archive => "archive",
        iqleb_formats::Family::Font => "font",
        iqleb_formats::Family::Model => "model",
    }
}

fn family_availability_block() -> String {
    let mut out = String::from(
        "export type FamilyAvailability = { registeredInput: boolean; registeredOutput: boolean };\n\
export const FAMILY_AVAILABILITY: Record<string, FamilyAvailability> = {\n",
    );
    for availability in FAMILY_AVAILABILITY {
        out.push_str(&format!(
            "  {}: {{ registeredInput: {}, registeredOutput: {} }},\n",
            ts_string(family_tag(availability.family)),
            availability.registered_input,
            availability.registered_output,
        ));
    }
    out.push_str("};\n");
    out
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

fn check_stale(path: &Path, rendered: &str) -> Result<(), String> {
    let existing = std::fs::read_to_string(path).map_err(|_| {
        format!(
            "{} is missing — run `cargo xtask gen-frontend-formats` and commit it",
            path.display()
        )
    })?;
    if same_content(&existing, rendered) {
        println!("{} is up to date", path.display());
        Ok(())
    } else {
        Err(format!(
            "{} has drifted from iqleb_formats — run `cargo xtask gen-frontend-formats` \
             and commit the result",
            path.display()
        ))
    }
}

#[cfg(test)]
mod frame_rate_target;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_frontend_formats_are_up_to_date() {
        let checked_in = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/formats.generated.ts");
        let existing = std::fs::read_to_string(&checked_in).unwrap_or_else(|e| {
            panic!(
                "reading {}: {e} — run `cargo xtask gen-frontend-formats` and commit it",
                checked_in.display()
            )
        });
        assert!(
            same_content(&existing, &render()),
            "src/formats.generated.ts is stale — rerun `cargo xtask gen-frontend-formats`"
        );
    }

    #[test]
    fn same_content_ignores_crlf() {
        assert!(same_content("a\nb\n", "a\r\nb\r\n"));
        assert!(same_content("", ""));
        assert!(!same_content("a\n", "b\n"));
        assert!(!same_content("a\r\nb\n", "a\r\nc\n"));
    }

    #[test]
    fn render_registers_document_and_presentation_both_ways() {
        let rendered = render();
        for family in ["document", "presentation"] {
            assert!(rendered.contains(&format!(
                "  \"{family}\": {{ registeredInput: true, registeredOutput: true }},"
            )));
        }
    }

    #[test]
    fn check_stale_reports_drift_with_the_regeneration_command() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("formats.generated.ts");

        let err = check_stale(&path, "x").unwrap_err();
        assert!(err.contains("gen-frontend-formats"), "{err}");

        std::fs::write(&path, "x").unwrap();
        let err = check_stale(&path, "y").unwrap_err();
        assert!(err.contains("drifted"), "{err}");
        assert!(err.contains("gen-frontend-formats"), "{err}");

        std::fs::write(&path, "y").unwrap();
        assert!(check_stale(&path, "y").is_ok());
    }
}
