use std::path::{Path, PathBuf};

use iqleb_formats::{
    route_maturity, shell_input_extensions, InputFormat, Maturity, OutputFormat,
    COMPOUND_INPUT_EXTENSIONS, COMPRESSION_EXTENSIONS,
};
use iqleb_shell_ext::menu::offers;

use crate::linux_actions::{offered_targets, write, TargetLabel};
use crate::sparse_manifest::xml_escape;

pub(crate) const WORKFLOW_DIR_NAME: &str = "Convert with Iqleb.workflow";

const SCRIPT_NAME: &str = "iqleb-quick-action.sh";
const EXTRA_COMPOUND_EXTENSIONS: [&str; 5] = ["tar.gz", "tar.zst", "tar.zstd", "tar.xz", "tar.bz2"];

const USAGE: &str = "\
usage: cargo xtask gen-macos-actions [--out-dir <dir>]

  --out-dir  Directory to (re)write 'Convert with Iqleb.workflow' into.
             Default: <repository>/scripts/macos";

fn parse_out_dir(args: &[String], repo_root: &Path) -> Result<PathBuf, String> {
    let mut out_dir = repo_root.join("scripts/macos");
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--out-dir" => {
                out_dir = iter
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| format!("--out-dir needs a value\n{USAGE}"))?
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    Ok(out_dir)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let out_dir = parse_out_dir(args, &repo_root)?;
    let script_source = repo_root.join("scripts/macos").join(SCRIPT_NAME);
    let rows = write_all(&out_dir, &script_source)?;
    println!(
        "macOS Finder Quick Action written to {}",
        out_dir.join(WORKFLOW_DIR_NAME).display()
    );
    println!("  Resources/formats.tsv  ({rows} routes)");
    Ok(())
}

pub(crate) fn write_all(out_dir: &Path, script_source: &Path) -> Result<usize, String> {
    let contents_dir = out_dir.join(WORKFLOW_DIR_NAME).join("Contents");
    let resources_dir = contents_dir.join("Resources");
    std::fs::create_dir_all(&resources_dir)
        .map_err(|e| format!("creating {}: {e}", resources_dir.display()))?;

    write(&contents_dir.join("Info.plist"), &info_plist())?;
    write(&contents_dir.join("document.wflow"), &document_wflow())?;

    let (tsv, rows) = formats_tsv();
    write(&resources_dir.join("formats.tsv"), &tsv)?;

    let script_dest = resources_dir.join(SCRIPT_NAME);
    std::fs::copy(script_source, &script_dest).map_err(|e| {
        format!(
            "copying {} to {}: {e}",
            script_source.display(),
            script_dest.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script_dest, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("making {} executable: {e}", script_dest.display()))?;
    }
    Ok(rows)
}

fn info_plist() -> String {
    [
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">"#,
        r#"<plist version="1.0">"#,
        "<dict>",
        "\t<key>NSServices</key>",
        "\t<array>",
        "\t\t<dict>",
        "\t\t\t<key>NSMenuItem</key>",
        "\t\t\t<dict>",
        "\t\t\t\t<key>default</key>",
        "\t\t\t\t<string>Convert with Iqleb</string>",
        "\t\t\t</dict>",
        "\t\t\t<key>NSMessage</key>",
        "\t\t\t<string>runWorkflowAsService</string>",
        "\t\t\t<key>NSRequiredContext</key>",
        "\t\t\t<dict>",
        "\t\t\t\t<key>NSApplicationIdentifier</key>",
        "\t\t\t\t<string>com.apple.finder</string>",
        "\t\t\t</dict>",
        "\t\t\t<key>NSSendFileTypes</key>",
        "\t\t\t<array>",
        "\t\t\t\t<string>public.item</string>",
        "\t\t\t</array>",
        "\t\t</dict>",
        "\t</array>",
        "</dict>",
        "</plist>",
        "",
    ]
    .join("\n")
}

fn runner_command() -> String {
    [
        "set -uo pipefail",
        r#"script="${IQLEB_QUICK_ACTION_SCRIPT:-}""#,
        r#"if [ -z "$script" ] || [ ! -r "$script" ]; then"#,
        r#"    script="$HOME/Library/Services/Convert with Iqleb.workflow/Contents/Resources/iqleb-quick-action.sh""#,
        "fi",
        r#"if [ ! -r "$script" ]; then"#,
        r#"    script="/Library/Services/Convert with Iqleb.workflow/Contents/Resources/iqleb-quick-action.sh""#,
        "fi",
        r#"if [ ! -r "$script" ]; then"#,
        r#"    printf '%s\n' "Convert with Iqleb: missing iqleb-quick-action.sh" >&2"#,
        "    exit 1",
        "fi",
        r#"[ "$#" -eq 0 ] && exit 0"#,
        r#"/bin/bash "$script" "$@""#,
        "status=$?",
        r#"[ "$status" -eq 1 ] && exit 0"#,
        r#"exit "$status""#,
    ]
    .join("\n")
}

fn document_wflow() -> String {
    let command = xml_escape(&runner_command());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>AMApplicationBuild</key>\n\
         \t<string>523</string>\n\
         \t<key>AMApplicationVersion</key>\n\
         \t<string>2.10</string>\n\
         \t<key>AMDocumentVersion</key>\n\
         \t<string>2</string>\n\
         \t<key>actions</key>\n\
         \t<array>\n\
         \t\t<dict>\n\
         \t\t\t<key>action</key>\n\
         \t\t\t<dict>\n\
         \t\t\t\t<key>AMAccepts</key>\n\
         \t\t\t\t<dict>\n\
         \t\t\t\t\t<key>Container</key>\n\
         \t\t\t\t\t<string>List</string>\n\
         \t\t\t\t\t<key>Optional</key>\n\
         \t\t\t\t\t<true/>\n\
         \t\t\t\t\t<key>Types</key>\n\
         \t\t\t\t\t<array>\n\
         \t\t\t\t\t\t<string>com.apple.cocoa.string</string>\n\
         \t\t\t\t\t</array>\n\
         \t\t\t\t</dict>\n\
         \t\t\t\t<key>AMActionVersion</key>\n\
         \t\t\t\t<string>2.0.3</string>\n\
         \t\t\t\t<key>AMApplication</key>\n\
         \t\t\t\t<array>\n\
         \t\t\t\t\t<string>Automator</string>\n\
         \t\t\t\t</array>\n\
         \t\t\t\t<key>AMParameterProperties</key>\n\
         \t\t\t\t<dict>\n\
         \t\t\t\t\t<key>COMMAND_STRING</key>\n\
         \t\t\t\t\t<dict/>\n\
         \t\t\t\t\t<key>CheckedForUserDefaultShell</key>\n\
         \t\t\t\t\t<dict/>\n\
         \t\t\t\t\t<key>inputMethod</key>\n\
         \t\t\t\t\t<dict/>\n\
         \t\t\t\t\t<key>shell</key>\n\
         \t\t\t\t\t<dict/>\n\
         \t\t\t\t\t<key>source</key>\n\
         \t\t\t\t\t<dict/>\n\
         \t\t\t\t</dict>\n\
         \t\t\t\t<key>AMProvides</key>\n\
         \t\t\t\t<dict>\n\
         \t\t\t\t\t<key>Container</key>\n\
         \t\t\t\t\t<string>List</string>\n\
         \t\t\t\t\t<key>Types</key>\n\
         \t\t\t\t\t<array>\n\
         \t\t\t\t\t\t<string>com.apple.cocoa.string</string>\n\
         \t\t\t\t\t</array>\n\
         \t\t\t\t</dict>\n\
         \t\t\t\t<key>ActionBundlePath</key>\n\
         \t\t\t\t<string>/System/Library/Automator/Run Shell Script.action</string>\n\
         \t\t\t\t<key>ActionName</key>\n\
         \t\t\t\t<string>Run Shell Script</string>\n\
         \t\t\t\t<key>ActionParameters</key>\n\
         \t\t\t\t<dict>\n\
         \t\t\t\t\t<key>COMMAND_STRING</key>\n\
         \t\t\t\t\t<string>{command}</string>\n\
         \t\t\t\t\t<key>CheckedForUserDefaultShell</key>\n\
         \t\t\t\t\t<true/>\n\
         \t\t\t\t\t<key>inputMethod</key>\n\
         \t\t\t\t\t<integer>1</integer>\n\
         \t\t\t\t\t<key>shell</key>\n\
         \t\t\t\t\t<string>/bin/bash</string>\n\
         \t\t\t\t\t<key>source</key>\n\
         \t\t\t\t\t<string></string>\n\
         \t\t\t\t</dict>\n\
         \t\t\t\t<key>BundleIdentifier</key>\n\
         \t\t\t\t<string>com.apple.RunShellScript</string>\n\
         \t\t\t\t<key>CFBundleVersion</key>\n\
         \t\t\t\t<string>2.0.3</string>\n\
         \t\t\t\t<key>CanShowSelectedItemsWhenRun</key>\n\
         \t\t\t\t<false/>\n\
         \t\t\t\t<key>CanShowWhenRun</key>\n\
         \t\t\t\t<true/>\n\
         \t\t\t\t<key>Category</key>\n\
         \t\t\t\t<array>\n\
         \t\t\t\t\t<string>AMCategoryUtilities</string>\n\
         \t\t\t\t</array>\n\
         \t\t\t\t<key>Class Name</key>\n\
         \t\t\t\t<string>RunShellScriptAction</string>\n\
         \t\t\t\t<key>InputUUID</key>\n\
         \t\t\t\t<string>1C9C5E7B-0A1D-4F2A-8B5D-0E2D1A1D1B1A</string>\n\
         \t\t\t\t<key>Keywords</key>\n\
         \t\t\t\t<array>\n\
         \t\t\t\t\t<string>Shell</string>\n\
         \t\t\t\t</array>\n\
         \t\t\t\t<key>OutputUUID</key>\n\
         \t\t\t\t<string>2D0C5E7B-0A1D-4F2A-8B5D-0E2D1A1D1B1A</string>\n\
         \t\t\t\t<key>UUID</key>\n\
         \t\t\t\t<string>3E0C5E7B-0A1D-4F2A-8B5D-0E2D1A1D1B1A</string>\n\
         \t\t\t\t<key>UnlocalizedApplications</key>\n\
         \t\t\t\t<array>\n\
         \t\t\t\t\t<string>Automator</string>\n\
         \t\t\t\t</array>\n\
         \t\t\t\t<key>arguments</key>\n\
         \t\t\t\t<dict/>\n\
         \t\t\t</dict>\n\
         \t\t</dict>\n\
         \t</array>\n\
         \t<key>connectors</key>\n\
         \t<dict/>\n\
         \t<key>workflowMetaData</key>\n\
         \t<dict>\n\
         \t\t<key>applicationBundleID</key>\n\
         \t\t<string>com.apple.finder</string>\n\
         \t\t<key>applicationBundleIDsByPath</key>\n\
         \t\t<dict>\n\
         \t\t\t<key>/System/Library/CoreServices/Finder.app</key>\n\
         \t\t\t<string>com.apple.finder</string>\n\
         \t\t</dict>\n\
         \t\t<key>inputTypeIdentifier</key>\n\
         \t\t<string>com.apple.Automator.fileSystemObject</string>\n\
         \t\t<key>outputTypeIdentifier</key>\n\
         \t\t<string>com.apple.Automator.nothing</string>\n\
         \t\t<key>presentationMode</key>\n\
         \t\t<integer>15</integer>\n\
         \t\t<key>processesInput</key>\n\
         \t\t<integer>0</integer>\n\
         \t\t<key>serviceApplicationBundleID</key>\n\
         \t\t<string>com.apple.finder</string>\n\
         \t\t<key>serviceApplicationPath</key>\n\
         \t\t<string>/System/Library/CoreServices/Finder.app</string>\n\
         \t\t<key>serviceInputTypeIdentifier</key>\n\
         \t\t<string>com.apple.Automator.fileSystemObject</string>\n\
         \t\t<key>serviceOutputTypeIdentifier</key>\n\
         \t\t<string>com.apple.Automator.nothing</string>\n\
         \t\t<key>serviceProcessesInput</key>\n\
         \t\t<integer>0</integer>\n\
         \t\t<key>systemImageName</key>\n\
         \t\t<string>NSActionTemplate</string>\n\
         \t\t<key>useAutomaticInputType</key>\n\
         \t\t<integer>0</integer>\n\
         \t\t<key>workflowTypeIdentifier</key>\n\
         \t\t<string>com.apple.Automator.servicesMenu</string>\n\
         \t</dict>\n\
         </dict>\n\
         </plist>\n"
    )
}

fn collect_extensions() -> Vec<(String, InputFormat)> {
    let mut result = Vec::new();
    let mut push = |ext: &str, format: InputFormat| {
        result.push((ext.to_owned(), format));
    };

    for ext in shell_input_extensions() {
        if let Some(format) = InputFormat::from_extension(ext) {
            push(ext, format);
            if format.reads_compressed() {
                for wrapper in COMPRESSION_EXTENSIONS {
                    push(&format!("{ext}.{wrapper}"), format);
                }
            }
        }
    }

    for ext in COMPOUND_INPUT_EXTENSIONS
        .iter()
        .copied()
        .chain(EXTRA_COMPOUND_EXTENSIONS)
    {
        let resolved = InputFormat::from_extension(ext)
            .or_else(|| InputFormat::from_path(Path::new(&format!("sample.{ext}"))).ok());
        if let Some(format) = resolved {
            push(ext, format);
        }
    }

    result
}

fn formats_tsv() -> (String, usize) {
    let mut out = String::new();
    let mut count = 0usize;
    let targets = offered_targets();
    for (ext, input) in collect_extensions() {
        let base_ext = InputFormat::from_extension(&ext).map_or_else(
            || {
                ext.rsplit_once('.')
                    .filter(|(_, suffix)| COMPRESSION_EXTENSIONS.contains(suffix))
                    .map_or(ext.as_str(), |(base, _)| base)
            },
            |_| ext.as_str(),
        );
        let same_as = OutputFormat::from_extension(base_ext);
        for (rank, target) in targets.iter().enumerate() {
            if !offers(input, *target) || same_as == Some(*target) {
                continue;
            }
            let tier = if route_maturity(input, *target) == Some(Maturity::Beta) {
                "beta"
            } else {
                "stable"
            };
            out.push_str(&format!(
                "{ext}\t{}\t{}\t{tier}\t{rank}\n",
                target.token(),
                target.label_word()
            ));
            count += 1;
        }
    }
    (out, count)
}

#[cfg(test)]
mod tests;
