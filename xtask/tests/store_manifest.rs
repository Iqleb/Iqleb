use std::path::Path;
use std::process::{Command, Output, Stdio};

use iqleb_formats::{shell_input_extensions, COMPRESSION_EXTENSIONS};
use iqleb_shell_ext::identity::{CLSID_IQLEB_CONVERT_COMMAND, SHELL_EXT_DLL_FILE};

use crate::common::stderr;

fn run_store(args: &[&str], out_dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("gen-store-package")
        .args(args)
        .arg("--out-dir")
        .arg(out_dir)
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .expect("run xtask gen-store-package")
}

fn png_dimensions(path: &Path) -> (u32, u32) {
    let bytes = std::fs::read(path).expect("read png");
    assert!(bytes.len() >= 24, "png too short: {}", path.display());
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", path.display());
    assert_eq!(&bytes[12..16], b"IHDR", "{}", path.display());
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (width, height)
}

#[test]
fn manifest_only_writes_non_sparse_manifest_with_alias_and_com_server() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("stage");
    let output = run_store(
        &[
            "--publisher",
            "CN=Test Publisher",
            "--version",
            "1.2.3",
            "--manifest-only",
        ],
        &out,
    );
    assert!(output.status.success(), "{}", stderr(&output));

    let manifest = std::fs::read_to_string(out.join("AppxManifest.xml")).unwrap();
    assert!(manifest.contains(r#"<rescap:Capability Name="runFullTrust" />"#));
    for forbidden in [
        "unvirtualizedResources",
        "AllowExternalContent",
        "AppListEntry",
        "RuntimeBehavior",
        "TrustLevel",
    ] {
        assert!(!manifest.contains(forbidden), "unexpected {forbidden}");
    }

    assert_eq!(manifest.matches("<Application ").count(), 1);
    assert!(manifest.contains(r#"EntryPoint="Windows.FullTrustApplication""#));
    assert!(manifest.contains(r#"desktop4:SupportsMultipleInstances="true""#));
    assert!(manifest.contains(r#"Version="1.2.3.0""#));
    assert!(manifest.contains(r#"ProcessorArchitecture="x64""#));

    assert!(manifest.contains(r#"<uap5:Extension Category="windows.appExecutionAlias""#));
    assert!(manifest.contains(r#"Executable="iqleb.exe""#));
    assert!(manifest.contains(r#"desktop4:Subsystem="console""#));
    assert!(manifest.contains(r#"<uap5:ExecutionAlias Alias="iqleb.exe" />"#));

    assert!(manifest.contains("<com:SurrogateServer"));
    assert!(manifest.contains(CLSID_IQLEB_CONVERT_COMMAND));
    assert!(manifest.contains(&format!(r#"Path="{SHELL_EXT_DLL_FILE}""#)));
    assert!(manifest.contains(r#"ThreadingModel="STA""#));

    assert!(manifest.contains("<desktop4:FileExplorerContextMenus>"));
    for ext in shell_input_extensions().chain(COMPRESSION_EXTENSIONS.iter().copied()) {
        assert!(
            manifest.contains(&format!(r#"<desktop5:ItemType Type=".{ext}">"#)),
            "missing .{ext}"
        );
    }
    assert!(manifest.contains(r#"<desktop5:ItemType Type=".ts">"#));

    assert!(!out.join("iqleb-app.exe").exists());
    assert!(!out.join("iqleb.exe").exists());
    assert!(!out.join(SHELL_EXT_DLL_FILE).exists());
}

#[test]
fn manifest_escapes_xml_special_characters_in_identity_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("stage");
    let output = run_store(
        &[
            "--publisher",
            r#"CN=A & B <"C's">"#,
            "--package-name",
            "Org.App&Co",
            "--display-name",
            "Iqleb <Offline>",
            "--publisher-display-name",
            "Ahed & Co",
            "--manifest-only",
        ],
        &out,
    );
    assert!(output.status.success(), "{}", stderr(&output));

    let manifest = std::fs::read_to_string(out.join("AppxManifest.xml")).unwrap();
    assert!(manifest.contains(r#"Publisher="CN=A &amp; B &lt;&quot;C&apos;s&quot;&gt;""#));
    assert!(manifest.contains(r#"Name="Org.App&amp;Co""#));
    assert!(manifest.contains("<DisplayName>Iqleb &lt;Offline&gt;</DisplayName>"));
    assert!(manifest.contains("<PublisherDisplayName>Ahed &amp; Co</PublisherDisplayName>"));
    assert!(manifest.contains(r#"ShortName="Iqleb &lt;Offline&gt;""#));
}

#[test]
fn generated_store_assets_have_exact_dimensions_and_no_unqualified_duplicates() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("stage");
    let output = run_store(&["--publisher", "CN=Test", "--manifest-only"], &out);
    assert!(output.status.success(), "{}", stderr(&output));

    let assets = out.join("Assets");
    for bare in [
        "StoreLogo.png",
        "Square44x44Logo.png",
        "Square71x71Logo.png",
        "Square150x150Logo.png",
        "Square310x310Logo.png",
        "Wide310x150Logo.png",
    ] {
        assert!(!assets.join(bare).exists(), "unexpected unqualified {bare}");
    }

    let expected = [
        ("StoreLogo.scale-100.png", (50, 50)),
        ("StoreLogo.scale-125.png", (63, 63)),
        ("StoreLogo.scale-150.png", (75, 75)),
        ("StoreLogo.scale-200.png", (100, 100)),
        ("StoreLogo.scale-400.png", (200, 200)),
        ("Square44x44Logo.scale-100.png", (44, 44)),
        ("Square44x44Logo.scale-400.png", (176, 176)),
        ("Square44x44Logo.targetsize-16.png", (16, 16)),
        (
            "Square44x44Logo.targetsize-48_altform-unplated.png",
            (48, 48),
        ),
        (
            "Square44x44Logo.targetsize-256_altform-unplated.png",
            (256, 256),
        ),
        ("Square71x71Logo.scale-100.png", (71, 71)),
        ("Square150x150Logo.scale-200.png", (300, 300)),
        ("Square310x310Logo.scale-100.png", (310, 310)),
        ("Square310x310Logo.scale-200.png", (620, 620)),
        ("Wide310x150Logo.scale-100.png", (310, 150)),
        ("Wide310x150Logo.scale-200.png", (620, 300)),
        ("Wide310x150Logo.scale-400.png", (1240, 600)),
    ];
    for (name, dims) in expected {
        assert_eq!(png_dimensions(&assets.join(name)), dims, "{name}");
    }
}

#[test]
fn full_staging_copies_binaries_notices_and_renders_listing_assets() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("app.exe");
    let cli = tmp.path().join("cli.exe");
    let dll = tmp.path().join("ext.dll");
    std::fs::write(&exe, b"app-stub").unwrap();
    std::fs::write(&cli, b"cli-stub").unwrap();
    std::fs::write(&dll, b"dll-stub").unwrap();

    let out = tmp.path().join("stage");
    let listing = tmp.path().join("listing");
    let output = run_store(
        &[
            "--publisher",
            "CN=Test",
            "--exe",
            exe.to_str().unwrap(),
            "--cli",
            cli.to_str().unwrap(),
            "--dll",
            dll.to_str().unwrap(),
            "--listing-assets-dir",
            listing.to_str().unwrap(),
        ],
        &out,
    );
    assert!(output.status.success(), "{}", stderr(&output));

    assert_eq!(
        std::fs::read(out.join("iqleb-app.exe")).unwrap(),
        b"app-stub"
    );
    assert_eq!(std::fs::read(out.join("iqleb.exe")).unwrap(), b"cli-stub");
    assert_eq!(
        std::fs::read(out.join(SHELL_EXT_DLL_FILE)).unwrap(),
        b"dll-stub"
    );
    assert!(out.join("LICENSE").is_file());
    assert!(out.join("THIRD-PARTY-NOTICES.md").is_file());
    assert!(out.join("AppxManifest.xml").is_file());

    assert_eq!(
        png_dimensions(&listing.join("store-logo-300x300.png")),
        (300, 300)
    );
    assert_eq!(
        png_dimensions(&listing.join("box-art-1080x1080.png")),
        (1080, 1080)
    );
    assert_eq!(
        png_dimensions(&listing.join("poster-art-720x1080.png")),
        (720, 1080)
    );

    let layout = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["check-release-layout", "--layout", "windows-store", "--dir"])
        .arg(&out)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(layout.status.success(), "{}", stderr(&layout));
}

#[test]
fn rejects_missing_publisher_and_invalid_arch() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("stage");

    let missing_pub = run_store(&["--manifest-only"], &out);
    assert!(!missing_pub.status.success());
    assert!(stderr(&missing_pub).contains("--publisher"));

    let bad_arch = run_store(
        &[
            "--publisher",
            "CN=Test",
            "--arch",
            "riscv64",
            "--manifest-only",
        ],
        &out,
    );
    assert!(!bad_arch.status.success());
    assert!(stderr(&bad_arch).contains("--arch"));

    let empty_name = run_store(
        &[
            "--publisher",
            "CN=Test",
            "--package-name",
            "   ",
            "--manifest-only",
        ],
        &out,
    );
    assert!(!empty_name.status.success());
    assert!(stderr(&empty_name).contains("--package-name"));
}
