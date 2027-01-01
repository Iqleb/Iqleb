fn workflow() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/release.yml"),
    )
    .unwrap()
    .replace("\r\n", "\n")
}

fn job(workflow: &str, name: &str) -> String {
    let start = workflow
        .find(&format!("\n  {name}:\n"))
        .unwrap_or_else(|| panic!("no job {name} in release.yml"));
    workflow[start + 1..]
        .lines()
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .map(|line| format!("{line}\n"))
        .collect()
}

fn expected(job: &str) -> Vec<String> {
    let mut names: Vec<String> = job
        .split("--expect ")
        .skip(1)
        .map(|rest| {
            rest.split_whitespace()
                .next()
                .unwrap()
                .replace(['"', '\'', ')'], "")
        })
        .filter(|name| !name.starts_with('$'))
        .collect();
    names.sort();
    names
}

#[test]
fn no_build_waits_for_another_and_only_the_last_job_publishes() {
    let workflow = workflow();
    let (windows, linux, macos, publish) = (
        job(&workflow, "windows"),
        job(&workflow, "linux"),
        job(&workflow, "macos"),
        job(&workflow, "publish"),
    );
    for build in [&windows, &linux, &macos] {
        assert!(!build.contains("    needs:"));
        assert!(!build.contains("gh release"));
        assert!(!build.contains("contents: write"));
    }
    assert!(publish.contains("    needs: [windows, linux, macos]\n"));
    assert_eq!(publish.matches("gh release create").count(), 1);
}

#[test]
fn a_failed_macos_build_does_not_stop_the_windows_and_linux_release() {
    let publish = job(&workflow(), "publish");
    assert!(publish.contains(
        "    if: ${{ !cancelled() && needs.windows.result == 'success' && needs.linux.result == 'success' }}\n"
    ));
    assert!(publish.contains("      WITH_MACOS: ${{ needs.macos.result == 'success' }}\n"));
}

#[test]
fn a_release_without_macos_neither_ships_nor_expects_nor_announces_its_files() {
    let publish = job(&workflow(), "publish");
    assert!(step(&publish, "Download the deliverables of every build").contains(
        "pattern: ${{ needs.macos.result == 'success' && 'iqleb-{windows-*,linux,macos-*}' || 'iqleb-{windows-*,linux}' }}\n"
    ));
    let check = step(
        &publish,
        "Verify the manifest covers exactly the expected deliverables",
    );
    let without_macos = check
        .split_once("if [ \"$WITH_MACOS\" != true ]; then\n")
        .and_then(|(_, rest)| rest.split_once("          fi\n"))
        .unwrap()
        .0;
    assert!(without_macos.contains("macos=()\n"));
    assert!(without_macos.contains(
        "names=$(cargo xtask sbom-files --job windows && cargo xtask sbom-files --job linux)\n"
    ));
    assert!(check.contains(" \"${macos[@]}\" "));
    let notes = step(
        &publish,
        "Assemble the release text and the full change list",
    );
    assert!(notes.contains(
        "if [ \"$WITH_MACOS\" != true ]; then\n            notes_args+=(--without-macos)\n"
    ));
}

#[test]
fn the_published_checksums_cover_every_build_the_change_list_and_the_release_manifest() {
    let workflow = workflow();
    let mut all = expected(&job(&workflow, "windows"));
    all.extend(expected(&job(&workflow, "linux")));
    all.extend(expected(&job(&workflow, "macos")));
    all.push("iqleb-changes.md".into());
    all.push("iqleb-release-manifest.json".into());
    all.sort();
    assert_eq!(expected(&job(&workflow, "publish")), all);
}

#[test]
fn the_release_manifest_is_written_from_the_builds_files_and_attested() {
    let publish = job(&workflow(), "publish");
    let steps = steps(&publish);
    let write = position(&steps, "name: Write the release manifest\n");
    assert!(position(&steps, "name: Check each build's manifest") < write);
    assert!(write < position(&steps, "name: Assemble the release text"));
    assert!(!steps[write].contains("        if: "));
    assert!(steps[write]
        .contains("if [ \"$WITH_MACOS\" != true ]; then manifest_args+=(--without-macos); fi\n"));
    assert!(steps[write].contains(
        "cargo xtask sbom-manifest --dir dist/release --source-sha \"$(git rev-parse HEAD)\" --out dist/release/iqleb-release-manifest.json \"${manifest_args[@]}\""
    ));
    assert!(steps[position(&steps, "name: Attest build provenance")]
        .contains("            dist/release/iqleb-release-manifest.json\n"));
}

#[test]
fn the_release_body_is_the_checked_summary_and_the_change_list_is_an_asset() {
    let publish = job(&workflow(), "publish");
    assert!(publish
        .contains("--out dist/release/iqleb-changes.md --body \"$RUNNER_TEMP/release-body.md\""));
    assert!(publish.contains("--notes-file \"$RUNNER_TEMP/release-body.md\""));
    assert!(publish.contains("gh release create \"$GITHUB_REF_NAME\" dist/release/* "));
}

fn step(job: &str, name: &str) -> String {
    job.split("      - name: ")
        .find(|step| step.starts_with(&format!("{name}\n")))
        .unwrap_or_else(|| panic!("no step {name}"))
        .to_string()
}

#[test]
fn the_standalone_windows_cli_is_published_with_its_notices() {
    let windows = job(&workflow(), "windows");
    assert!(step(&windows, "Assemble the release deliverables")
        .contains("Copy-Item LICENSE, THIRD-PARTY-NOTICES.md dist/release/ -Force\n"));
    let provenance = step(
        &windows,
        "Attest build provenance for the Windows deliverables",
    );
    for file in ["LICENSE", "THIRD-PARTY-NOTICES.md"] {
        assert!(expected(&windows).contains(&file.to_string()), "{file}");
        assert!(
            provenance.contains(&format!("            dist/release/{file}\n")),
            "{file}"
        );
    }
}

#[test]
fn the_installed_windows_installer_is_checked_on_every_trigger_before_the_manifest() {
    let windows = job(&workflow(), "windows");
    let name = "Verify the installed Windows installer layout";
    let check = step(&windows, name);
    assert!(!check.contains("        if: "));
    assert!(check.contains("dist/release/*-setup.exe"));
    assert!(check.contains("if ($install.ExitCode -ne 0) { throw"));
    assert!(check
        .trim_end()
        .ends_with("cargo xtask check-release-layout --layout windows-installer --dir $installed"));
    let position = |name: &str| windows.find(&format!("- name: {name}\n")).unwrap();
    assert!(position("Assemble the release deliverables") < position(name));
    assert!(position(name) < position("Write the SHA256SUMS manifest"));
}

#[test]
fn no_appimage_is_built() {
    assert!(!workflow().to_lowercase().contains("appimage"));
}

#[test]
fn each_build_checks_its_own_sboms_and_the_published_manifest_covers_all_of_them() {
    let workflow = workflow();
    for (name, command) in [
        ("windows", "$sboms = cargo xtask sbom-files --job windows |"),
        (
            "linux",
            "names=$(cargo xtask sbom-files --job linux)\n          sboms=()",
        ),
        (
            "macos",
            "names=$(cargo xtask sbom-files --job macos)\n          sboms=()",
        ),
        (
            "publish",
            "names=$(cargo xtask sbom-files)\n          macos=(",
        ),
    ] {
        let job = job(&workflow, name);
        assert!(job.contains(command), "{name}");
        let sboms = if name == "windows" {
            "@sboms\n"
        } else {
            "\"${sboms[@]}\"\n"
        };
        let check = job
            .split_inclusive('\n')
            .find(|line| line.contains("cargo xtask verify-checksums"))
            .unwrap();
        assert!(check.ends_with(sboms), "{name}: {check}");
    }
    for (name, download_is_pinned) in [
        ("windows", "SHA256).Hash -ne $env:CYCLONEDX_CLI_SHA256"),
        ("linux", "\"$CYCLONEDX_CLI_SHA256  $tool\" | sha256sum -c -"),
        (
            "macos",
            "\"$CYCLONEDX_CLI_SHA256  $tool\" | shasum -a 256 -c -",
        ),
    ] {
        let job = job(&workflow, name);
        assert!(job.contains("            dist/release/*.cdx.json\n"));
        assert!(job.contains(download_is_pinned), "{name}");
        assert!(job.contains("validate --input-file \"dist/release/$name\""));
        assert!(job.contains("--fail-on-errors"));
    }
}

#[test]
fn the_manifest_and_sbom_checks_run_on_every_trigger() {
    let workflow = workflow();
    for name in ["windows", "linux", "macos", "publish"] {
        let job = job(&workflow, name);
        for step in job.split("      - name: ").skip(1) {
            if step.starts_with("Verify the manifest") || step.starts_with("Validate the Cyclone") {
                assert!(!step.contains("        if: "), "{name}: {step}");
            }
        }
    }
}

fn steps(job: &str) -> Vec<&str> {
    job.split("\n      - ").skip(1).collect()
}

fn position(steps: &[&str], start: &str) -> usize {
    steps
        .iter()
        .position(|step| step.starts_with(start))
        .unwrap_or_else(|| panic!("no step {start}"))
}

#[test]
fn only_the_macos_job_deploys_to_the_release_environment() {
    let workflow = workflow();
    for name in ["windows", "linux", "publish"] {
        assert!(
            !job(&workflow, name).contains("\n    environment:"),
            "{name}"
        );
    }
    assert!(job(&workflow, "windows").contains("\n    # environment: release "));
    assert!(job(&workflow, "macos").contains("\n    environment: release\n"));
}

#[test]
fn a_tag_without_every_apple_secret_fails_before_the_macos_build() {
    let macos = job(&workflow(), "macos");
    let presence = macos
        .lines()
        .find(|line| line.starts_with("      HAVE_APPLE_SIGNING: "))
        .unwrap();
    for secret in [
        "APPLE_CERTIFICATE",
        "APPLE_CERTIFICATE_PASSWORD",
        "APPLE_SIGNING_IDENTITY",
        "APPLE_API_ISSUER",
        "APPLE_API_KEY",
        "APPLE_API_KEY_BASE64",
        "KEYCHAIN_PASSWORD",
    ] {
        assert!(
            presence.contains(&format!("secrets.{secret} != ''")),
            "{secret}"
        );
    }
    assert_eq!(presence.matches(" && ").count(), 6);
    let gate = steps(&macos)[0];
    assert!(gate.starts_with("name: Require the Apple signing secrets on a tag\n"));
    assert!(gate.contains(
        "if: startsWith(github.ref, 'refs/tags/') && env.HAVE_APPLE_SIGNING != 'true'\n"
    ));
    assert!(gate.contains("exit 1\n"));
}

#[test]
fn shipped_macos_files_are_checked_on_every_tag_before_the_manifest() {
    let macos = job(&workflow(), "macos");
    let steps = steps(&macos);
    let verify = position(&steps, "name: Verify the signatures and the notarization");
    assert!(verify < position(&steps, "name: Write the SHA256SUMS manifest"));
    for part in [
        "if: startsWith(github.ref, 'refs/tags/') || env.HAVE_APPLE_SIGNING == 'true'\n",
        "codesign --verify --deep --strict --verbose=2 \"$app\"\n",
        "codesign --verify --strict --verbose=2 \"$RUNNER_TEMP/cli/iqleb\"\n",
        "xcrun stapler validate \"$app\"\n",
        "xcrun stapler validate \"$dmg\"\n",
        "assess -t exec \"$app\"\n",
        "grep -qx 'source=Notarized Developer ID'",
    ] {
        assert!(steps[verify].contains(part), "{part}");
    }
}

#[test]
fn the_apple_credentials_are_always_removed_before_the_files_are_assembled() {
    let macos = job(&workflow(), "macos");
    let steps = steps(&macos);
    let cleanup = position(&steps, "name: Remove the temporary keychain");
    assert!(steps[cleanup].contains("        if: always()\n"));
    assert!(steps[cleanup].contains("security delete-keychain"));
    assert!(steps[cleanup].contains(".appstoreconnect/private_keys"));
    for (index, step) in steps.iter().enumerate() {
        assert!(index < cleanup || !step.contains("secrets."), "{step}");
    }
}

#[test]
fn the_macos_binaries_target_the_minimum_system_the_bundle_declares() {
    let config = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/tauri.macos.conf.json"),
    )
    .unwrap();
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    let minimum = config["bundle"]["macOS"]["minimumSystemVersion"]
        .as_str()
        .unwrap();
    assert!(job(&workflow(), "macos").contains(&format!(
        "\n      MACOSX_DEPLOYMENT_TARGET: \"{minimum}\"\n"
    )));
}

#[test]
fn the_macos_binaries_are_refused_when_they_link_a_library_macos_lacks() {
    let macos = job(&workflow(), "macos");
    assert!(macos.contains("\n      LZMA_API_STATIC: \"1\"\n"));
    assert!(macos.contains("\n      BZIP2_NO_PKG_CONFIG: \"1\"\n"));
    let steps = steps(&macos);
    let check = position(&steps, "name: Check that the shipped binaries link only");
    assert!(check < position(&steps, "name: Bundle, sign and notarize the app"));
    assert!(!steps[check].contains("        if: "));
    assert!(steps[check].contains("otool -L \"$UNIVERSAL_DIR/$binary\""));
    assert!(steps[check].contains("exit 1\n"));
}

#[test]
fn only_v0_1_0_and_its_prereleases_may_publish_unsigned_windows_files() {
    let windows = job(&workflow(), "windows");
    let gate = step(
        &windows,
        "Verify Authenticode signatures on the shipped files",
    );
    assert!(gate.contains(
        "        if: env.HAVE_TRUSTED_SIGNING == 'true' || (startsWith(github.ref, 'refs/tags/') && github.ref_name != 'v0.1.0' && !startsWith(github.ref_name, 'v0.1.0-'))\n"
    ));
}

#[test]
fn the_release_text_calls_the_windows_files_signed_only_when_the_build_signed_them() {
    let workflow = workflow();
    assert!(job(&workflow, "windows")
        .contains("    outputs:\n      signed: ${{ env.HAVE_TRUSTED_SIGNING }}\n"));
    let publish = job(&workflow, "publish");
    assert!(publish.contains("      WINDOWS_SIGNED: ${{ needs.windows.outputs.signed }}\n"));
    assert!(publish.contains(
        "if [ \"$WINDOWS_SIGNED\" = true ]; then\n            notes_args+=(--signed-windows)\n"
    ));
}

#[test]
fn the_cli_is_signed_hardened_under_its_own_identifier_before_it_goes_into_the_app() {
    let macos = job(&workflow(), "macos");
    let steps = steps(&macos);
    let sign = position(&steps, "name: Sign the CLI that goes into the app\n");
    assert!(position(&steps, "name: Import the Developer ID certificate") < sign);
    assert!(sign < position(&steps, "name: Bundle, sign and notarize the app"));
    assert!(steps[sign].contains("if: env.HAVE_APPLE_SIGNING == 'true'\n"));
    assert!(steps[sign].contains(
        "codesign --force --options runtime --timestamp --identifier com.iqleb.desktop.cli --sign \"$APPLE_SIGNING_IDENTITY\" \"$UNIVERSAL_DIR/iqleb\"\n"
    ));
    assert_eq!(macos.matches("codesign --force").count(), 1);
}

#[test]
fn both_bundle_commands_put_the_cli_and_the_generated_quick_action_into_the_app() {
    let macos = job(&workflow(), "macos");
    let steps = steps(&macos);
    let generate = position(&steps, "name: Generate the Finder Quick Action\n");
    assert!(generate < position(&steps, "name: Import the Developer ID certificate"));
    assert!(!steps[generate].contains("        if: "));
    assert!(
        steps[generate].contains("cargo xtask gen-macos-actions --out-dir target/macos-actions")
    );
    for name in [
        "name: Bundle, sign and notarize the app",
        "name: Bundle the app and the .dmg unsigned",
    ] {
        let bundle = steps[position(&steps, name)];
        assert!(
            bundle.contains("--config src-tauri/macos/bundle.conf.json"),
            "{name}"
        );
    }
    assert!(macos.contains("\n      UNIVERSAL_DIR: target/universal-apple-darwin/release\n"));
    let overlay = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../src-tauri/macos/bundle.conf.json"),
    )
    .unwrap();
    let overlay: serde_json::Value = serde_json::from_str(&overlay).unwrap();
    assert_eq!(
        overlay["bundle"]["macOS"]["files"],
        serde_json::json!({
            "MacOS/iqleb": "../target/universal-apple-darwin/release/iqleb",
            "Resources/Convert with Iqleb.workflow": "../target/macos-actions/Convert with Iqleb.workflow",
        })
    );
}

#[test]
fn the_cli_and_the_quick_action_inside_the_app_are_checked() {
    let macos = job(&workflow(), "macos");
    let steps = steps(&macos);
    let layouts = steps[position(&steps, "name: Verify the macOS release layouts")];
    assert!(!layouts.contains("        if: "));
    for part in [
        "cmp \"$app/Contents/MacOS/iqleb\" \"$RUNNER_TEMP/cli/iqleb\"\n",
        "lipo \"$app/Contents/MacOS/iqleb\" -verify_arch arm64 x86_64\n",
        "\"$app/Contents/MacOS/iqleb\" --version\n",
        "workflow=\"$app/Contents/Resources/Convert with Iqleb.workflow/Contents\"\n",
        "plutil -lint \"$workflow/Info.plist\" \"$workflow/document.wflow\"\n",
        "test -s \"$workflow/Resources/formats.tsv\"\n",
        "test -s \"$workflow/Resources/iqleb-quick-action.sh\"\n",
    ] {
        assert!(layouts.contains(part), "{part}");
    }
    let verify = steps[position(&steps, "name: Verify the signatures and the notarization")];
    for part in [
        "codesign --verify --strict --verbose=2 \"$app/Contents/MacOS/iqleb\"\n",
        "signature=$(codesign -dvv \"$app/Contents/MacOS/iqleb\" 2>&1)\n",
        "grep -qE '^CodeDirectory .* flags=0x[0-9a-f]+\\([a-z,-]*runtime' <<< \"$signature\"\n",
        "grep -qx 'Identifier=com.iqleb.desktop.cli' <<< \"$signature\"\n",
        "grep -q '^Authority=Developer ID Application: ' <<< \"$signature\"\n",
    ] {
        assert!(verify.contains(part), "{part}");
    }
}

#[cfg(unix)]
#[test]
fn only_a_signed_build_names_its_publisher_without_the_prefix_and_team_id() {
    let macos = job(&workflow(), "macos");
    let build = step(
        &macos,
        "Build iqleb-app and iqleb (CLI) for both architectures",
    );
    assert!(build.contains("APPLE_SIGNING_IDENTITY: ${{ secrets.APPLE_SIGNING_IDENTITY }}\n"));
    let script: String = build
        .split_once("        run: |\n")
        .unwrap()
        .1
        .lines()
        .map(|line| format!("{}\n", line.trim_start()))
        .collect();
    let stubbed = format!(
        "cargo() {{ echo \"${{IQLEB_SIGNED_PUBLISHER-unset}}\"; }}\nlipo() {{ :; }}\nmkdir() {{ :; }}\n{script}"
    );
    for (signing, publisher) in [("true", "Jane Doe (Trading)"), ("false", "unset")] {
        let output = std::process::Command::new("bash")
            .args(["-eo", "pipefail", "-c", &stubbed])
            .env_remove("IQLEB_SIGNED_PUBLISHER")
            .env("HAVE_APPLE_SIGNING", signing)
            .env(
                "APPLE_SIGNING_IDENTITY",
                "Developer ID Application: Jane Doe (Trading) (AB12CD34EF)",
            )
            .env("UNIVERSAL_DIR", "universal")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{publisher}\n{publisher}\n"),
            "{signing}"
        );
    }
}
