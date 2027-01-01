use std::path::{Path, PathBuf};

pub(crate) const NOTICE_FILES: [&str; 2] = ["LICENSE", "THIRD-PARTY-NOTICES.md"];

const DEB: &[&str] = &[
    "usr/share/doc/iqleb/THIRD-PARTY-NOTICES.md",
    "usr/bin/iqleb-app",
    "usr/bin/iqleb",
    "usr/share/man/man1/iqleb.1",
    "usr/share/man/man1/iqleb-convert.1",
    "usr/share/man/man1/iqleb-inspect.1",
    "usr/share/man/man1/iqleb-formats.1",
    "usr/share/man/man1/iqleb-addons.1",
    "usr/share/man/man1/iqleb-help.1",
    "usr/share/bash-completion/completions/iqleb",
    "usr/share/zsh/vendor-completions/_iqleb",
    "usr/share/fish/vendor_completions.d/iqleb.fish",
    "usr/share/applications/*.desktop",
    "usr/share/icons/hicolor/32x32/apps/iqleb-app.png",
    "usr/share/icons/hicolor/128x128/apps/iqleb-app.png",
    "usr/share/icons/hicolor/256x256@2/apps/iqleb-app.png",
];

const WINDOWS_INSTALLER: &[&str] = &[
    "iqleb-app.exe",
    "iqleb.exe",
    "iqleb_shell_ext.dll",
    "iqleb-sparse.msix",
    "Assets/StoreLogo.png",
    "Assets/Square150x150Logo.png",
    "Assets/Square44x44Logo.png",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "uninstall.exe",
];

const WINDOWS_STORE: &[&str] = &[
    "AppxManifest.xml",
    "iqleb-app.exe",
    "iqleb.exe",
    "iqleb_shell_ext.dll",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "Assets/StoreLogo.scale-100.png",
    "Assets/StoreLogo.scale-200.png",
    "Assets/Square44x44Logo.scale-100.png",
    "Assets/Square44x44Logo.scale-200.png",
    "Assets/Square44x44Logo.targetsize-16_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-24_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-32_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-48_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-256_altform-unplated.png",
    "Assets/Square71x71Logo.scale-100.png",
    "Assets/Square71x71Logo.scale-200.png",
    "Assets/Square150x150Logo.scale-100.png",
    "Assets/Square150x150Logo.scale-200.png",
    "Assets/Square310x310Logo.scale-100.png",
    "Assets/Square310x310Logo.scale-200.png",
    "Assets/Wide310x150Logo.scale-100.png",
    "Assets/Wide310x150Logo.scale-200.png",
];

const LAYOUTS: [(&str, &[&str]); 5] = [
    ("windows-zip", &["LICENSE", "THIRD-PARTY-NOTICES.md"]),
    ("windows-installer", WINDOWS_INSTALLER),
    ("windows-store", WINDOWS_STORE),
    ("cli-tarball", &["LICENSE", "THIRD-PARTY-NOTICES.md"]),
    ("deb", DEB),
];

const USAGE: &str = "\
usage: cargo xtask check-release-layout --layout <windows-zip|windows-installer|windows-store|cli-tarball|deb> --dir <dir>

  --layout  Which release deliverable <dir> holds: windows-zip (the
            stage-install-dir output), windows-installer (the directory the
            NSIS installer installed into), windows-store (the full non-sparse
            MSIX staging directory), cli-tarball (the extracted CLI tarball) or
            deb (the extracted payload, e.g. from `dpkg-deb -x`).
  --dir     Directory the deliverable was extracted or staged into.

Fails, naming every file, when a file declared for the layout is missing or
empty. A declared `<dir>/*.<ext>` needs exactly one such file. The
windows-installer layout declares both executables, the shell extension, the
sparse package, its three logos, the notices and uninstall.exe. The
windows-store layout declares the manifest, both executables, the shell
extension, the notices and qualified Store PNG assets. The deb layout declares
the notices, both binaries, the man pages, the shell completions, the desktop
entry and the icons. See docs/legal/README.md and
docs/engineering/releases.md for the declared paths.";

fn present(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn matches_once(dir: &Path, pattern: &str) -> bool {
    let (folder, suffix) = pattern.rsplit_once("/*").unwrap_or(("", pattern));
    std::fs::read_dir(dir.join(folder)).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(suffix))
            .filter(|entry| present(&entry.path()))
            .count()
            == 1
    })
}

fn missing(layout: &str, dir: &Path) -> Result<Vec<String>, String> {
    let (_, declared) = LAYOUTS
        .iter()
        .find(|(name, _)| *name == layout)
        .ok_or_else(|| format!("unknown layout '{layout}'\n{USAGE}"))?;
    Ok(declared
        .iter()
        .filter(|file| {
            if file.contains('*') {
                !matches_once(dir, file)
            } else {
                !present(&dir.join(file))
            }
        })
        .map(|file| file.to_string())
        .collect())
}

pub(crate) fn stage_notices(root: &Path, out_dir: &Path) -> Result<(), String> {
    for file in NOTICE_FILES {
        let (from, to) = (root.join(file), out_dir.join(file));
        std::fs::copy(&from, &to)
            .map_err(|e| format!("copying {} -> {}: {e}", from.display(), to.display()))?;
    }
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut layout = None;
    let mut dir = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--layout" => layout = Some(value("--layout")?),
            "--dir" => dir = Some(PathBuf::from(value("--dir")?)),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    let layout = layout.ok_or_else(|| format!("--layout is required\n{USAGE}"))?;
    let dir = dir.ok_or_else(|| format!("--dir is required\n{USAGE}"))?;
    let absent = missing(&layout, &dir)?;
    if !absent.is_empty() {
        return Err(format!(
            "{layout} layout in {} lacks declared file(s): {}",
            dir.display(),
            absent.join(", ")
        ));
    }
    println!(
        "{layout} layout in {} holds every declared file",
        dir.display()
    );
    Ok(())
}
