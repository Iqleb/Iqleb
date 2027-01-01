use std::io::Read;
use std::path::Path;

use serde::Serialize;

const OS_RELEASE_LIMIT: u64 = 64 * 1024;
const MAX_DISTRIBUTION_CHARS: usize = 80;
const MAX_SIBLINGS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum InstallKind {
    WindowsInstaller,
    WindowsZip,
    MicrosoftStore,
    Deb,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(optional_fields))]
pub(crate) struct AppInfo {
    version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<&'static str>,
    arch: &'static str,
    platform: &'static str,
    install_kind: InstallKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    distribution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    publisher: Option<&'static str>,
    cli_installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    update_page_url: Option<String>,
}

pub(crate) fn release_date(epoch: &str) -> Option<String> {
    let days = (epoch.trim().parse::<u64>().ok()? / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

pub(crate) fn install_kind(platform: &str, exe: &Path, siblings: &[String]) -> InstallKind {
    let beside = |matches: fn(&str) -> bool| {
        siblings
            .iter()
            .any(|name| matches(&name.to_ascii_lowercase()))
    };
    match platform {
        "windows" if beside(|name| name == "uninstall.exe") => InstallKind::WindowsInstaller,
        "windows" if beside(|name| name.ends_with(".msix")) => InstallKind::WindowsZip,
        "windows" if beside(|name| name == "appxmanifest.xml") => InstallKind::MicrosoftStore,
        "linux" if exe.starts_with("/usr/bin") => InstallKind::Deb,
        _ => InstallKind::Other,
    }
}

pub(crate) fn cli_installed(platform: &str, siblings: &[String], in_usr_bin: bool) -> bool {
    match platform {
        "windows" => siblings
            .iter()
            .any(|name| name.eq_ignore_ascii_case("iqleb.exe")),
        "linux" => in_usr_bin || siblings.iter().any(|name| name == "iqleb"),
        "macos" => false,
        _ => siblings.iter().any(|name| name == "iqleb"),
    }
}

pub(crate) fn distribution_name(os_release: impl Read) -> Option<String> {
    let mut bytes = Vec::new();
    os_release
        .take(OS_RELEASE_LIMIT)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let name: String = ["PRETTY_NAME=", "NAME="]
        .iter()
        .find_map(|key| text.lines().find_map(|line| line.strip_prefix(key)))?
        .trim()
        .trim_matches(['"', '\''])
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_DISTRIBUTION_CHARS)
        .collect();
    (!name.is_empty()).then_some(name)
}

pub(crate) fn build_fact(value: Option<&'static str>) -> Option<&'static str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

pub(crate) fn arch_name(arch: &'static str) -> &'static str {
    match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn siblings(exe: &Path) -> Vec<String> {
    exe.parent()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .map(|entries| {
            entries
                .flatten()
                .take(MAX_SIBLINGS)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn install_kind_for(exe: &Path, siblings: &[String]) -> InstallKind {
    #[cfg(windows)]
    if crate::packaged_menu::is_full_packaged() {
        return InstallKind::MicrosoftStore;
    }
    install_kind(std::env::consts::OS, exe, siblings)
}

pub(crate) fn current_install_kind() -> InstallKind {
    let exe = std::env::current_exe().unwrap_or_default();
    let siblings = siblings(&exe);
    install_kind_for(&exe, &siblings)
}

fn app_info_with(
    install_kind: InstallKind,
    os: &'static str,
    arch: &'static str,
    siblings: &[String],
    in_usr_bin: bool,
    distribution: Option<String>,
    publisher: Option<&'static str>,
) -> AppInfo {
    let version = env!("CARGO_PKG_VERSION");
    AppInfo {
        version,
        release_date: release_date(env!("IQLEB_BUILD_EPOCH")),
        commit: build_fact(Some(env!("IQLEB_BUILD_COMMIT"))),
        arch: arch_name(arch),
        platform: os,
        install_kind,
        distribution,
        publisher,
        cli_installed: cli_installed(os, siblings, in_usr_bin),
        update_page_url: super::update_page::update_page_url_for_install(
            install_kind,
            os,
            arch,
            version,
        ),
    }
}

#[tauri::command]
pub(crate) fn app_info() -> AppInfo {
    let exe = std::env::current_exe().unwrap_or_default();
    let siblings = siblings(&exe);
    let install_kind = install_kind_for(&exe, &siblings);
    let distribution = std::fs::File::open("/etc/os-release")
        .ok()
        .filter(|_| cfg!(target_os = "linux"))
        .and_then(distribution_name);
    app_info_with(
        install_kind,
        std::env::consts::OS,
        std::env::consts::ARCH,
        &siblings,
        Path::new("/usr/bin/iqleb").is_file(),
        distribution,
        build_fact(option_env!("IQLEB_SIGNED_PUBLISHER")),
    )
}

#[cfg(test)]
mod tests;
