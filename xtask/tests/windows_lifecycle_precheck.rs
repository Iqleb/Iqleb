#![cfg(windows)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RECORDER: &str = r#"
param([string]$Script, [string]$Installer, [string]$Log, [switch]$Force, [switch]$Package)
$global:IqlebLog = $Log
$global:IqlebPackage = $Package
function Add-Call([string]$Name) { [IO.File]::AppendAllText($global:IqlebLog, "$Name`n") }
function Get-AppxPackage { if ($global:IqlebPackage) { [pscustomobject]@{ Version = "0.1.0.0"; InstallLocation = "elsewhere" } } }
function Remove-AppxPackage { Add-Call "Remove-AppxPackage" }
function Start-Process { Add-Call "Start-Process"; [pscustomobject]@{ ExitCode = 1 } }
function New-Item { Add-Call "New-Item" }
function Remove-Item { Add-Call "Remove-Item" }
function Set-Content { Add-Call "Set-Content" }
function Set-Acl { Add-Call "Set-Acl" }
function cargo { Add-Call "cargo" }
function node { Add-Call "node" }
& $Script -Installer $Installer -Force:$Force
exit $LASTEXITCODE
"#;

const SCENARIOS: &str = r#"
param([string]$Precheck, [string]$Root)
$ErrorActionPreference = "Stop"
. $Precheck
function New-Key([string[]]$Subkeys, [hashtable]$Values = @{}) {
    $key = [pscustomobject]@{ Subkeys = $Subkeys; Values = $Values }
    $key | Add-Member ScriptMethod GetSubKeyNames { $this.Subkeys }
    $key | Add-Member ScriptMethod GetValueNames { @($this.Values.Keys) }
    $key | Add-Member ScriptMethod GetValue { param($Name) $this.Values[$Name] } -PassThru
}
function Test-Scenario([string]$Name, [hashtable]$Added = @{}, [string[]]$Files = @()) {
    $dir = Join-Path $Root $Name
    foreach ($file in $Files) { New-Item -ItemType File -Force -Path (Join-Path $dir $file) | Out-Null }
    $registry = @{
        "Software\Classes" = New-Key ".xyz", "SystemFileAssociations"
        "Software\Classes\.xyz" = New-Key @() @{ "Content Type" = "text/plain" }
        "Software\Classes\SystemFileAssociations" = New-Key ".csv"
        "Software\Classes\SystemFileAssociations\.csv\shell\Edit" = New-Key @()
        "Environment" = New-Key @() @{ Path = "C:\Tools;Q:\missing;$dir\bin;" }
    }
    foreach ($path in $Added.Keys) { $registry[$path] = $Added[$path] }
    $open = { param($Path) $registry[$Path] }.GetNewClosure()
    $traces = Find-IqlebTraces -Programs "$dir\programs" -Desktop "$dir\desktop" -AppData "$dir\roaming" -LocalAppData "$dir\local" -Work "$dir\work" -OpenKey $open
    foreach ($trace in $traces) { "$Name|$($trace.Replace("$dir\", ''))" }
    "$Name|end"
}
Test-Scenario "clean" -Files "programs\Other.lnk", "desktop\Other.lnk", "roaming\other\settings.json", "local\other.txt", "bin\other.exe"
Test-Scenario "installed-apps" @{ "Software\Microsoft\Windows\CurrentVersion\Uninstall\Iqleb" = New-Key @() }
Test-Scenario "open-with" @{ "Software\Classes\Applications\iqleb-app.exe" = New-Key @() }
Test-Scenario "verb" @{ "Software\Classes\SystemFileAssociations\.csv\shell\ConvertWithIqleb" = New-Key @() }
Test-Scenario "type-marker" @{ "Software\Classes\.xyz" = New-Key @() @{ IqlebMenu = "" } }
Test-Scenario "path-named" @{ "Environment" = New-Key @() @{ Path = "C:\Tools;C:\Apps\Iqleb\" } }
Test-Scenario "path-cli" -Files "bin\iqleb.exe"
Test-Scenario "path-app" -Files "bin\iqleb-app.exe"
Test-Scenario "start-menu" -Files "programs\Iqleb.lnk"
Test-Scenario "start-menu-folder" -Files "programs\Iqleb\Iqleb.lnk"
Test-Scenario "desktop" -Files "desktop\Iqleb.lnk"
Test-Scenario "settings" -Files "roaming\com.iqleb.desktop\settings.json"
Test-Scenario "local-data" -Files "local\com.iqleb.desktop\EBWebView\state"
Test-Scenario "default-install" -Files "local\Iqleb\notes.txt"
Test-Scenario "work" -Files "work\mine.csv"
"#;

fn powershell(driver: &str, args: &[&str], envs: &[(&str, &Path)]) -> (bool, String) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("driver.ps1");
    fs::write(&file, driver).unwrap();
    let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let output = Command::new(system32.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&file)
        .args(args)
        .env_remove("PSModulePath")
        .env(
            "PSModuleAnalysisCachePath",
            folder.path().join("module-cache"),
        )
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .output()
        .expect("run powershell.exe");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

fn scripts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/windows")
}

fn files_in(root: &Path, folder: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.strip_prefix(root).unwrap().to_path_buf();
        if name.starts_with(r"local\Microsoft") {
            continue;
        }
        if path.is_dir() {
            found.insert(name, Vec::new());
            files_in(root, &path, found);
        } else {
            found.insert(name, fs::read(&path).unwrap());
        }
    }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    files_in(root, root, &mut found);
    found
}

fn assert_refused_without_a_change(planted: &str, switches: &[&str], reason: &str) {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().join("profile");
    for folder in ["roaming", "local", "temp"] {
        fs::create_dir_all(profile.join(folder)).unwrap();
    }
    let planted = profile.join(planted);
    fs::create_dir_all(planted.parent().unwrap()).unwrap();
    fs::write(&planted, b"mine").unwrap();
    let checkout = root.path().join(r"checkout\scripts\windows");
    fs::create_dir_all(&checkout).unwrap();
    for entry in fs::read_dir(scripts()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), checkout.join(entry.file_name())).unwrap();
    }
    let installer = root.path().join("Iqleb_0.1.0_x64-setup.exe");
    fs::write(&installer, b"").unwrap();
    let log = root.path().join("calls.log");
    let before = snapshot(&profile);

    let mut args = vec![
        "-Script",
        checkout.join("installer-lifecycle.ps1").to_str().unwrap(),
        "-Installer",
        installer.to_str().unwrap(),
        "-Log",
        log.to_str().unwrap(),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    args.extend(switches.iter().map(|switch| switch.to_string()));
    let temp = profile.join("temp");
    let (succeeded, text) = powershell(
        RECORDER,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        &[
            ("APPDATA", &profile.join("roaming")),
            ("LOCALAPPDATA", &profile.join("local")),
            ("TEMP", &temp),
            ("TMP", &temp),
        ],
    );

    assert_eq!(fs::read_to_string(&log).unwrap_or_default(), "", "{text}");
    assert_eq!(snapshot(&profile), before, "{text}");
    assert!(!succeeded, "{text}");
    assert!(text.replace(['\r', '\n'], "").contains(reason), "{text}");
}

#[test]
fn a_settings_file_stops_the_lifecycle_before_any_change() {
    assert_refused_without_a_change(
        r"roaming\com.iqleb.desktop\settings.json",
        &[],
        r"profile\roaming\com.iqleb.desktop",
    );
}

#[test]
fn an_existing_work_directory_stops_the_lifecycle_before_any_change() {
    assert_refused_without_a_change(
        r"temp\iqleb-lifecycle-work\mine.csv",
        &[],
        r"profile\temp\iqleb-lifecycle-work",
    );
}

#[test]
fn force_does_not_pass_an_installation_without_a_package() {
    assert_refused_without_a_change(
        r"local\Iqleb\iqleb-app.exe",
        &["-Force"],
        r"profile\local\Iqleb",
    );
}

#[test]
fn force_with_a_package_does_not_pass_other_traces() {
    assert_refused_without_a_change(
        r"local\Iqleb\iqleb-app.exe",
        &["-Force", "-Package"],
        r"profile\local\Iqleb",
    );
}

#[test]
fn a_registered_package_stops_the_lifecycle_without_force() {
    assert_refused_without_a_change(r"local\other.txt", &["-Package"], "pass -Force");
}

#[test]
fn the_pre_check_names_each_trace_and_passes_a_clean_profile() {
    let root = tempfile::tempdir().unwrap();
    let precheck = scripts().join("installer-precheck.ps1");
    let (succeeded, text) = powershell(
        SCENARIOS,
        &[
            "-Precheck",
            precheck.to_str().unwrap(),
            "-Root",
            root.path().to_str().unwrap(),
        ],
        &[],
    );
    assert!(succeeded, "{text}");
    let classes = r"HKCU\Software\Classes";
    let expected = [
        ("clean", None),
        (
            "installed-apps",
            Some(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Iqleb".into()),
        ),
        (
            "open-with",
            Some(format!(r"{classes}\Applications\iqleb-app.exe")),
        ),
        (
            "verb",
            Some(format!(
                r"{classes}\SystemFileAssociations\.csv\shell\ConvertWithIqleb"
            )),
        ),
        ("type-marker", Some(format!(r"{classes}\.xyz IqlebMenu"))),
        ("path-named", Some(r"user PATH entry C:\Apps\Iqleb\".into())),
        ("path-cli", Some("user PATH entry bin".into())),
        ("path-app", Some("user PATH entry bin".into())),
        ("start-menu", Some(r"programs\Iqleb.lnk".into())),
        ("start-menu-folder", Some(r"programs\Iqleb".into())),
        ("desktop", Some(r"desktop\Iqleb.lnk".into())),
        ("settings", Some(r"roaming\com.iqleb.desktop".into())),
        ("local-data", Some(r"local\com.iqleb.desktop".into())),
        ("default-install", Some(r"local\Iqleb".into())),
        ("work", Some("work".into())),
    ];
    let wanted: Vec<String> = expected
        .into_iter()
        .flat_map(|(name, trace): (&str, Option<String>)| {
            trace
                .into_iter()
                .chain(["end".to_owned()])
                .map(move |line| format!("{name}|{line}"))
        })
        .collect();
    assert_eq!(text.lines().collect::<Vec<_>>(), wanted);
}
