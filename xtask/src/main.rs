mod agent_config_check;
mod agent_parity;
mod agent_skills;
mod alloc_lint;
mod api_surface;
mod bench;
mod checksums;
mod cli_docs;
mod damage_replay;
mod deny;
mod dev;
#[cfg(all(test, unix))]
mod exec_ready;
#[cfg(all(test, unix))]
mod exec_ready_tests;
mod frontend_formats;
mod frontend_sbom;
mod fuzz_smoke;
mod help;
mod hostile_replay;
mod impact;
mod independent_readers;
mod ipc_contract;
#[cfg(test)]
mod line_endings;
mod linux_actions;
#[cfg(all(test, target_os = "linux"))]
mod linux_install;
mod lock_packages;
mod macos_actions;
#[cfg(all(test, unix))]
mod macos_install;
mod merge_check;
mod module_graph;
#[cfg(test)]
mod msrv;
mod network_crates;
mod pe_imports;
mod pr_evidence;
mod preflight;
mod producer_replay;
mod release_layout;
mod release_notes;
mod running_exe;
mod sample_images;
mod sbom_files;
mod sbom_manifest;
mod site_data;
mod sparse_manifest;
#[cfg(test)]
mod sparse_manifest_tests;
mod stage;
mod store_manifest;
mod test_cmd;
mod test_registry;
mod third_party_notices;
mod unused;
mod usage;
mod verify_checksums;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use iqleb_formats::{COMPRESSION_EXTENSIONS, INPUT_EXTENSIONS};
use iqleb_shell_ext::identity::{
    APPLICATION_ID, APP_EXE_FILE, CLSID_IQLEB_CONVERT_COMMAND, PACKAGE_NAME, SHELL_EXT_DLL_FILE,
    SPARSE_PACKAGE_FILE,
};

use help::*;
use sparse_manifest::*;
use usage::*;

const ASSETS: &[&str] = &[
    "StoreLogo.png",
    "Square150x150Logo.png",
    "Square44x44Logo.png",
];

fn main() -> ExitCode {
    if let Some(status) = merge_check::pass_through_status() {
        std::process::exit(status);
    }
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<Result<_, _>>()
    {
        Ok(args) => args,
        Err(arg) => {
            eprintln!("xtask: argument is not valid Unicode: {arg:?}");
            return ExitCode::from(1);
        }
    };
    if let Some(code) = write_help_if_requested(&args, &mut std::io::stdout().lock()) {
        return ExitCode::from(code);
    }
    if let Some(code) = write_subcommand_help_if_requested(&args, &mut std::io::stdout().lock()) {
        return ExitCode::from(code);
    }
    if running_exe::relinks_itself(&args) {
        running_exe::step_aside();
    }
    let result = match args.first().map(String::as_str) {
        Some("gen-sparse-package") => run(&args[1..]),
        Some("gen-store-package") => store_manifest::run(&args[1..]),
        Some("stage-install-dir") => stage::run(&args[1..]),
        Some("check-release-layout") => release_layout::run(&args[1..]),
        Some("check-pe-imports") => pe_imports::run(&args[1..]),
        Some("sha256sums") => checksums::run(&args[1..]),
        Some("bench") => return bench::run(&args[1..]),
        Some("sbom-files") => sbom_files::run(&args[1..]),
        Some("frontend-sbom") => frontend_sbom::run(&args[1..]),
        Some("sbom-manifest") => sbom_manifest::run(&args[1..]),
        Some("verify-checksums") => verify_checksums::run(&args[1..]),
        Some("deny") => deny::run(&args[1..]),
        Some("release-notes") => release_notes::run(&args[1..]),
        Some("preflight") => preflight::run(&args[1..]),
        Some("test") => test_cmd::run(&args[1..]),
        Some("test-map") => repo_root().and_then(|root| impact::command(&root, &args[1..])),
        Some("pr-evidence") => pr_evidence::run(&args[1..]),
        Some("merge-check") => return merge_check::run(&args[1..]),
        Some("gen-linux-actions") => linux_actions::run(&args[1..]),
        Some("gen-macos-actions") => macos_actions::run(&args[1..]),
        Some("gen-frontend-formats") => frontend_formats::run(&args[1..]),
        Some("gen-ipc-contract") => ipc_contract::run(&args[1..]),
        Some("gen-site-data") => site_data::run(&args[1..]),
        Some("gen-test-registry") => test_registry::run(&args[1..]),
        Some("gen-cli-docs") => cli_docs::run(&args[1..]),
        Some("gen-sample-images") => sample_images::run(&args[1..]),
        Some("gen-agent-skills") => agent_skills::run(&args[1..]),
        Some("hostile-replay") => hostile_replay::run(&args[1..]),
        Some("damage-replay") => damage_replay::run(&args[1..]),
        Some("producer-replay") => producer_replay::run(&args[1..]),
        Some("fuzz-smoke") => fuzz_smoke::run(&args[1..]),
        Some("agent-parity") => agent_parity::run(&args[1..]),
        Some("alloc-lint") => alloc_lint::run(&args[1..]),
        Some("api-surface") => api_surface::run(&args[1..]),
        Some("independent-readers") => independent_readers::run(&args[1..]),
        Some("lock-packages") => lock_packages::run(&args[1..]),
        Some("network-crates") => network_crates::run(&args[1..]),
        Some("unused-deps") => unused::run_deps(&args[1..]),
        Some("unused-pub") => unused::run_pub(&args[1..]),
        Some("gen-third-party-notices") => third_party_notices::run(&args[1..]),
        Some("agent-config-check") => agent_config_check::run(&args[1..]),
        Some("run") => dev::run(&args[1..]),
        Some("cli") => dev::run_cli(&args[1..]),
        Some("desktop") => dev::run_desktop(&args[1..]),
        Some("explorer") => dev::run_explorer(&args[1..]),
        Some("all" | "build-all") => dev::run_all(&args[1..]),
        Some("clean") => dev::clean(&args[1..]),
        _ => {
            return ExitCode::from(write_unknown_usage(&mut std::io::stderr().lock()));
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            if args.first().map(String::as_str) == Some("release-notes") {
                ExitCode::from(release_notes::exit_code(&message))
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn repo_root() -> Result<PathBuf, String> {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .and_then(|xtask_dir| Path::new(&xtask_dir).parent().map(Path::to_path_buf))
        .ok_or_else(|| {
            "could not locate the checkout: run this through `cargo xtask`, which sets \
             CARGO_MANIFEST_DIR"
                .to_string()
        })
}

fn run(args: &[String]) -> Result<(), String> {
    let mut publisher: Option<String> = None;
    let mut version = env!("CARGO_PKG_VERSION").to_string();
    let mut arch = "x64".to_string();
    let mut out_dir = PathBuf::from("target/sparse-package");

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--publisher" => publisher = Some(value("--publisher")?),
            "--version" => version = value("--version")?,
            "--arch" => arch = value("--arch")?,
            "--out-dir" => out_dir = PathBuf::from(value("--out-dir")?),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    let publisher = publisher.ok_or_else(|| format!("--publisher is required\n{USAGE}"))?;
    if !matches!(arch.as_str(), "x64" | "arm64" | "x86" | "neutral") {
        return Err(format!(
            "--arch must be x64, arm64, x86 or neutral (got '{arch}')"
        ));
    }
    let version = pad_version(&version)?;

    let manifest = manifest_xml(&publisher, &version, &arch);
    let assets_dir = out_dir.join("Assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("creating {}: {e}", assets_dir.display()))?;
    let manifest_path = out_dir.join("AppxManifest.xml");
    std::fs::write(&manifest_path, &manifest)
        .map_err(|e| format!("writing {}: {e}", manifest_path.display()))?;

    let icons = repo_root()?.join("src-tauri/icons");
    for asset in ASSETS {
        let from = icons.join(asset);
        let to = assets_dir.join(asset);
        std::fs::copy(&from, &to)
            .map_err(|e| format!("copying {} -> {}: {e}", from.display(), to.display()))?;
    }

    println!(
        "Sparse-package staging directory ready: {}",
        out_dir.display()
    );
    println!("  Identity: Name={PACKAGE_NAME} Publisher={publisher} Version={version} ({arch})");
    println!("Next (on Windows, from a Windows SDK prompt):");
    println!(
        "  makeappx pack /d \"{}\" /p target\\{SPARSE_PACKAGE_FILE} /nv",
        out_dir.display()
    );
    println!(
        "  signtool sign /fd SHA256 /f <cert.pfx> /p <cert-password> target\\{SPARSE_PACKAGE_FILE}"
    );
    println!("The signing certificate's subject must byte-match the publisher above.");
    println!(
        "(stage-install-dir's --msix default is target\\{SPARSE_PACKAGE_FILE}, so pack there unless you pass --msix explicitly.)"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_help_aliases_write_usage_to_stdout_and_succeed() {
        for argument in ["--help", "-h", "help"] {
            let mut stdout = Vec::new();
            let code = write_help_if_requested(&[argument.to_string()], &mut stdout);

            assert_eq!(code, Some(0));
            assert_eq!(stdout, format!("{USAGE}\n").as_bytes());
        }
    }

    #[test]
    fn top_level_usage_lists_preflight_test_threads() {
        assert!(USAGE.contains("[--test-threads <N>]"));
    }

    #[test]
    fn subcommand_help_prints_only_that_subcommands_usage() {
        let mut stdout = Vec::new();
        let code = write_subcommand_help_if_requested(
            &["stage-install-dir".to_string(), "-h".to_string()],
            &mut stdout,
        );
        let text = String::from_utf8(stdout).unwrap();

        assert_eq!(code, Some(0));
        assert!(text.starts_with("usage: cargo xtask stage-install-dir [--exe <path>]"));
        assert!(text.contains("stage-install-dir flags:"));
        assert!(!text.contains("sha256sums"));
    }

    #[test]
    fn subcommand_help_ignores_self_helping_and_unknown_commands() {
        let mut stdout = Vec::new();
        for name in ["preflight", "deny", "bogus"] {
            let args = [name.to_string(), "--help".to_string()];
            assert_eq!(write_subcommand_help_if_requested(&args, &mut stdout), None);
        }
        assert!(stdout.is_empty());
    }

    #[test]
    fn unknown_top_level_argument_keeps_usage_on_stderr_and_fails() {
        let mut stdout = Vec::new();
        let code = write_help_if_requested(&["invalid".to_string()], &mut stdout);
        let mut stderr = Vec::new();

        assert_eq!(code, None);
        assert_eq!(write_unknown_usage(&mut stderr), 1);
        assert!(stdout.is_empty());
        assert_eq!(stderr, format!("{USAGE}\n").as_bytes());
    }

    #[test]
    fn manifest_registers_compression_wrappers_without_archives() {
        let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
        for ext in iqleb_formats::COMPRESSION_EXTENSIONS {
            assert!(
                manifest.contains(&format!(r#"<desktop5:ItemType Type=".{ext}">"#)),
                "missing .{ext}"
            );
        }
        for ext in ["zip", "tar", "tgz", "7z"] {
            assert!(manifest.contains(&format!(r#"<desktop5:ItemType Type=".{ext}">"#)));
        }
        assert!(!manifest.contains(r#"<desktop5:ItemType Type=".rar">"#));
    }

    #[test]
    fn pad_version_pads_short_versions_with_zeros() {
        assert_eq!(pad_version("0.1.0").unwrap(), "0.1.0.0");
        assert_eq!(pad_version("2").unwrap(), "2.0.0.0");
        assert_eq!(pad_version("1.2.3.4").unwrap(), "1.2.3.4");
    }

    #[test]
    fn pad_version_rejects_non_numeric_and_oversized_versions() {
        assert!(pad_version("1.2.3.4.5").is_err());
        assert!(pad_version("1.beta").is_err());
        assert!(pad_version("70000.0").is_err(), "parts must fit u16");
        assert!(pad_version("").is_err());
    }

    #[test]
    fn xml_escape_covers_the_five_special_characters() {
        assert_eq!(
            xml_escape(r#"CN=A & B <"C's">"#),
            "CN=A &amp; B &lt;&quot;C&apos;s&quot;&gt;"
        );
    }

    #[test]
    fn manifest_declares_one_item_type_per_readable_extension() {
        let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
        for ext in INPUT_EXTENSIONS {
            assert!(
                manifest.contains(&format!(r#"<desktop5:ItemType Type=".{ext}">"#)),
                "manifest is missing the .{ext} ItemType"
            );
        }
        assert_eq!(
            manifest.matches("<desktop5:ItemType").count(),
            INPUT_EXTENSIONS.len() + COMPRESSION_EXTENSIONS.len()
        );
    }

    #[test]
    fn manifest_ties_the_verbs_and_com_class_to_the_one_stable_clsid() {
        let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
        assert_eq!(
            manifest.matches(CLSID_IQLEB_CONVERT_COMMAND).count(),
            INPUT_EXTENSIONS.len() + COMPRESSION_EXTENSIONS.len() + 1,
        );
        assert!(manifest.contains(&format!(r#"Path="{SHELL_EXT_DLL_FILE}""#)));
        assert!(manifest.contains(r#"ThreadingModel="STA""#));
    }

    #[test]
    fn manifest_is_an_external_content_package_for_the_declared_identity() {
        let manifest = manifest_xml(r#"CN=Ahed & Co"#, "1.2.3.0", "x64");
        assert!(manifest.contains("<uap10:AllowExternalContent>true</uap10:AllowExternalContent>"));
        assert!(manifest.contains(&format!(r#"Identity Name="{PACKAGE_NAME}""#)));
        assert!(manifest.contains(r#"Publisher="CN=Ahed &amp; Co""#));
        assert!(manifest.contains(r#"Version="1.2.3.0""#));
        assert!(manifest.contains(&format!(r#"Executable="{APP_EXE_FILE}""#)));
        assert!(manifest.contains(r#"uap10:RuntimeBehavior="win32App""#));
    }

    #[test]
    fn manifest_declares_run_full_trust_for_the_packaged_win32_app() {
        let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
        assert!(manifest.contains(
            r#"xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities""#
        ));
        assert!(
            manifest.contains(r#"IgnorableNamespaces="uap uap10 com desktop4 desktop5 rescap""#)
        );
        assert!(manifest.contains(r#"<rescap:Capability Name="runFullTrust" />"#));
    }
}
