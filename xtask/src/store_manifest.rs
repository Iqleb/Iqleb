use std::path::{Path, PathBuf};

use image::imageops::{overlay, resize, FilterType};
use image::{ImageFormat, Rgba, RgbaImage};
use iqleb_shell_ext::identity::{
    APPLICATION_ID, APP_EXE_FILE, CLSID_IQLEB_CONVERT_COMMAND, PACKAGE_NAME, SHELL_EXT_DLL_FILE,
};

use crate::sparse_manifest::{item_types_xml, pad_version, xml_escape};

const CLI_EXE_FILE: &str = "iqleb.exe";
const SLATE_BACKGROUND: Rgba<u8> = Rgba([24, 24, 27, 255]);
const TRANSPARENT_BACKGROUND: Rgba<u8> = Rgba([0, 0, 0, 0]);

const SQUARE_SCALE_ASSETS: &[(&str, &[(u32, u32)])] = &[
    (
        "StoreLogo",
        &[(100, 50), (125, 63), (150, 75), (200, 100), (400, 200)],
    ),
    (
        "Square44x44Logo",
        &[(100, 44), (125, 55), (150, 66), (200, 88), (400, 176)],
    ),
    (
        "Square71x71Logo",
        &[(100, 71), (125, 89), (150, 107), (200, 142), (400, 284)],
    ),
    (
        "Square150x150Logo",
        &[(100, 150), (125, 188), (150, 225), (200, 300), (400, 600)],
    ),
    ("Square310x310Logo", &[(100, 310), (200, 620)]),
];

const TARGET_SIZES: &[u32] = &[16, 24, 32, 48, 256];

const WIDE_SCALE_ASSETS: &[(u32, u32, u32)] = &[
    (100, 310, 150),
    (125, 388, 188),
    (150, 465, 225),
    (200, 620, 300),
    (400, 1240, 600),
];

pub(crate) fn store_manifest_xml(
    package_name: &str,
    publisher: &str,
    display_name: &str,
    publisher_display_name: &str,
    version: &str,
    arch: &str,
) -> String {
    let package_name = xml_escape(package_name);
    let publisher = xml_escape(publisher);
    let display_name = xml_escape(display_name);
    let publisher_display_name = xml_escape(publisher_display_name);
    let item_types = item_types_xml();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap5="http://schemas.microsoft.com/appx/manifest/uap/windows10/5"
  xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10"
  xmlns:desktop4="http://schemas.microsoft.com/appx/manifest/desktop/windows10/4"
  xmlns:desktop5="http://schemas.microsoft.com/appx/manifest/desktop/windows10/5"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap5 com desktop4 desktop5 rescap">

  <Identity Name="{package_name}" ProcessorArchitecture="{arch}"
            Publisher="{publisher}"
            Version="{version}" />

  <Properties>
    <DisplayName>{display_name}</DisplayName>
    <PublisherDisplayName>{publisher_display_name}</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>

  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop"
                        MinVersion="10.0.19041.0"
                        MaxVersionTested="10.0.22621.0" />
  </Dependencies>

  <Resources><Resource Language="en-us" /></Resources>

  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>

  <Applications>
    <Application Id="{APPLICATION_ID}" Executable="{APP_EXE_FILE}"
                 EntryPoint="Windows.FullTrustApplication"
                 desktop4:SupportsMultipleInstances="true">
      <uap:VisualElements DisplayName="{display_name}"
                          Description="Convert data files offline on your machine"
                          BackgroundColor="transparent"
                          Square150x150Logo="Assets\Square150x150Logo.png"
                          Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile ShortName="{display_name}"
                         Square71x71Logo="Assets\Square71x71Logo.png"
                         Wide310x150Logo="Assets\Wide310x150Logo.png"
                         Square310x310Logo="Assets\Square310x310Logo.png" />
      </uap:VisualElements>
      <Extensions>
        <uap5:Extension Category="windows.appExecutionAlias"
                        Executable="{CLI_EXE_FILE}"
                        EntryPoint="Windows.FullTrustApplication">
          <uap5:AppExecutionAlias desktop4:Subsystem="console">
            <uap5:ExecutionAlias Alias="{CLI_EXE_FILE}" />
          </uap5:AppExecutionAlias>
        </uap5:Extension>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:SurrogateServer DisplayName="Iqleb context menu">
              <com:Class Id="{CLSID_IQLEB_CONVERT_COMMAND}"
                         Path="{SHELL_EXT_DLL_FILE}"
                         ThreadingModel="STA" />
            </com:SurrogateServer>
          </com:ComServer>
        </com:Extension>
        <desktop4:Extension Category="windows.fileExplorerContextMenus">
          <desktop4:FileExplorerContextMenus>
{item_types}
          </desktop4:FileExplorerContextMenus>
        </desktop4:Extension>
      </Extensions>
    </Application>
  </Applications>
</Package>
"#
    )
}

fn require_non_empty(flag: &str, value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err(format!("{flag} must not be empty"));
    }
    Ok(value.to_string())
}

fn save_png(image: &RgbaImage, path: &Path) -> Result<(), String> {
    image
        .save_with_format(path, ImageFormat::Png)
        .map_err(|e| format!("writing {}: {e}", path.display()))
}

fn write_resized_icon(
    source: &RgbaImage,
    width: u32,
    height: u32,
    path: &Path,
) -> Result<(), String> {
    let resized = resize(source, width, height, FilterType::Lanczos3);
    save_png(&resized, path)
}

fn write_centered_icon(
    source: &RgbaImage,
    width: u32,
    height: u32,
    icon_side: u32,
    background: Rgba<u8>,
    path: &Path,
) -> Result<(), String> {
    let side = icon_side.min(width).min(height);
    let mut canvas = RgbaImage::from_pixel(width, height, background);
    let resized = resize(source, side, side, FilterType::Lanczos3);
    let x = ((width - side) / 2) as i64;
    let y = ((height - side) / 2) as i64;
    overlay(&mut canvas, &resized, x, y);
    save_png(&canvas, path)
}

fn render_store_assets(source: &RgbaImage, assets_dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(assets_dir)
        .map_err(|e| format!("creating {}: {e}", assets_dir.display()))?;
    let mut count = 0;

    for (base, scales) in SQUARE_SCALE_ASSETS {
        for &(scale, edge) in *scales {
            let path = assets_dir.join(format!("{base}.scale-{scale}.png"));
            write_resized_icon(source, edge, edge, &path)?;
            count += 1;
        }
    }

    for &size in TARGET_SIZES {
        let plain = assets_dir.join(format!("Square44x44Logo.targetsize-{size}.png"));
        write_resized_icon(source, size, size, &plain)?;
        let unplated = assets_dir.join(format!(
            "Square44x44Logo.targetsize-{size}_altform-unplated.png"
        ));
        write_resized_icon(source, size, size, &unplated)?;
        count += 2;
    }

    for &(scale, width, height) in WIDE_SCALE_ASSETS {
        let icon_side = ((height as f32) * 0.6).round() as u32;
        let path = assets_dir.join(format!("Wide310x150Logo.scale-{scale}.png"));
        write_centered_icon(
            source,
            width,
            height,
            icon_side,
            TRANSPARENT_BACKGROUND,
            &path,
        )?;
        count += 1;
    }

    Ok(count)
}

fn render_listing_assets(source: &RgbaImage, listing_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(listing_dir)
        .map_err(|e| format!("creating {}: {e}", listing_dir.display()))?;
    write_resized_icon(
        source,
        300,
        300,
        &listing_dir.join("store-logo-300x300.png"),
    )?;
    write_centered_icon(
        source,
        1080,
        1080,
        (1080f32 * 0.55).round() as u32,
        SLATE_BACKGROUND,
        &listing_dir.join("box-art-1080x1080.png"),
    )?;
    write_centered_icon(
        source,
        720,
        1080,
        (720f32 * 0.55).round() as u32,
        SLATE_BACKGROUND,
        &listing_dir.join("poster-art-720x1080.png"),
    )?;
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let usage = crate::USAGE;
    let mut publisher: Option<String> = None;
    let mut package_name = PACKAGE_NAME.to_string();
    let mut display_name = "Iqleb".to_string();
    let mut publisher_display_name = "Iqleb".to_string();
    let mut version = env!("CARGO_PKG_VERSION").to_string();
    let mut arch = "x64".to_string();
    let mut exe = PathBuf::from("target/release").join(APP_EXE_FILE);
    let mut cli = PathBuf::from("target/release").join(CLI_EXE_FILE);
    let mut dll = PathBuf::from("target/release").join(SHELL_EXT_DLL_FILE);
    let mut out_dir = PathBuf::from("target/store-package");
    let mut listing_assets_dir: Option<PathBuf> = None;
    let mut manifest_only = false;

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{usage}"))
        };
        match flag.as_str() {
            "--publisher" => publisher = Some(value("--publisher")?),
            "--package-name" => package_name = value("--package-name")?,
            "--display-name" => display_name = value("--display-name")?,
            "--publisher-display-name" => {
                publisher_display_name = value("--publisher-display-name")?
            }
            "--version" => version = value("--version")?,
            "--arch" => arch = value("--arch")?,
            "--exe" => exe = PathBuf::from(value("--exe")?),
            "--cli" => cli = PathBuf::from(value("--cli")?),
            "--dll" => dll = PathBuf::from(value("--dll")?),
            "--out-dir" => out_dir = PathBuf::from(value("--out-dir")?),
            "--listing-assets-dir" => {
                listing_assets_dir = Some(PathBuf::from(value("--listing-assets-dir")?))
            }
            "--manifest-only" => manifest_only = true,
            other => return Err(format!("unknown flag '{other}'\n{usage}")),
        }
    }

    let publisher = require_non_empty(
        "--publisher",
        &publisher.ok_or_else(|| format!("--publisher is required\n{usage}"))?,
    )?;
    let package_name = require_non_empty("--package-name", &package_name)?;
    let display_name = require_non_empty("--display-name", &display_name)?;
    let publisher_display_name =
        require_non_empty("--publisher-display-name", &publisher_display_name)?;
    if !matches!(arch.as_str(), "x64" | "arm64" | "x86" | "neutral") {
        return Err(format!(
            "--arch must be x64, arm64, x86 or neutral (got '{arch}')"
        ));
    }
    let version = pad_version(&version)?;

    let binaries = [
        (&exe, APP_EXE_FILE),
        (&cli, CLI_EXE_FILE),
        (&dll, SHELL_EXT_DLL_FILE),
    ];
    if !manifest_only {
        for (source, name) in binaries {
            if !source.is_file() {
                return Err(format!(
                    "missing {name} at {} (pass --manifest-only to skip staging binaries)",
                    source.display()
                ));
            }
        }
    }

    let repo_root = crate::repo_root()?;
    let icon_path = repo_root.join("app-icon.png");
    let source = image::open(&icon_path)
        .map_err(|e| format!("opening {}: {e}", icon_path.display()))?
        .to_rgba8();

    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("creating {}: {e}", out_dir.display()))?;
    let manifest_path = out_dir.join("AppxManifest.xml");
    let manifest = store_manifest_xml(
        &package_name,
        &publisher,
        &display_name,
        &publisher_display_name,
        &version,
        &arch,
    );
    std::fs::write(&manifest_path, manifest)
        .map_err(|e| format!("writing {}: {e}", manifest_path.display()))?;

    let asset_count = render_store_assets(&source, &out_dir.join("Assets"))?;

    if let Some(ref listing_dir) = listing_assets_dir {
        render_listing_assets(&source, listing_dir)?;
    }

    if !manifest_only {
        for (from, name) in binaries {
            let to = out_dir.join(name);
            std::fs::copy(from, &to)
                .map_err(|e| format!("copying {} -> {}: {e}", from.display(), to.display()))?;
        }
        crate::release_layout::stage_notices(&repo_root, &out_dir)?;
    }

    println!(
        "Store package staging directory ready: {}",
        out_dir.display()
    );
    println!("  Identity: Name={package_name} Publisher={publisher} Version={version} ({arch})");
    println!("  Staged: AppxManifest.xml, Assets/ ({asset_count} PNG files)");
    if !manifest_only {
        println!(
            "  Binaries & notices: {APP_EXE_FILE}, {CLI_EXE_FILE}, {SHELL_EXT_DLL_FILE}, {}",
            crate::release_layout::NOTICE_FILES.join(", ")
        );
    }
    if let Some(listing_dir) = listing_assets_dir {
        println!(
            "  Listing assets: {} (store-logo-300x300.png, box-art-1080x1080.png, poster-art-720x1080.png)",
            listing_dir.display()
        );
    }
    println!("Next (on Windows, from a Windows SDK prompt):");
    println!("  makepri createconfig /cf priconfig.xml /dq en-US /pv 10.0.0 /o");
    println!(
        "  makepri new /pr \"{}\" /cf priconfig.xml /of \"{}\\resources.pri\" /in \"{package_name}\" /o",
        out_dir.display(),
        out_dir.display()
    );
    println!(
        "  makeappx pack /d \"{}\" /p Iqleb_{version}_{arch}.msix /o",
        out_dir.display()
    );
    Ok(())
}
