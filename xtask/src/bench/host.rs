use std::path::Path;

use serde_json::{json, Value};

use super::tools::stdout_of;

const UNKNOWN: &str = "unknown";

fn ask(program: &str, args: &[&str]) -> String {
    stdout_of(Path::new(program), args).unwrap_or_else(|| UNKNOWN.into())
}

fn field(file: &str, key: &str) -> Option<String> {
    std::fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(key)?.split_once(':'))
        .map(|(_, value)| value.trim().to_owned())
}

fn details(dir: &Path) -> [String; 4] {
    let path = dir.display().to_string();
    match std::env::consts::OS {
        "windows" => {
            let query = |script: String| ask("powershell", &["-NoProfile", "-Command", &script]);
            let drive = path.chars().next().unwrap_or('C');
            [
                query("[Environment]::OSVersion.Version.ToString()".into()),
                query("(Get-CimInstance Win32_Processor | Select-Object -First 1).Name".into()),
                query("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory".into()),
                query(format!("(Get-Volume -DriveLetter {drive}).FileSystem")),
            ]
        }
        "macos" => [
            ask("uname", &["-r"]),
            ask("sysctl", &["-n", "machdep.cpu.brand_string"]),
            ask("sysctl", &["-n", "hw.memsize"]),
            UNKNOWN.into(),
        ],
        _ => {
            let memory = field("/proc/meminfo", "MemTotal")
                .and_then(|text| text.trim_end_matches(" kB").parse::<u64>().ok())
                .map_or(UNKNOWN.into(), |kib| (kib * 1_024).to_string());
            [
                ask("uname", &["-r"]),
                field("/proc/cpuinfo", "model name").unwrap_or_else(|| UNKNOWN.into()),
                memory,
                ask("stat", &["-f", "-c", "%T", &path]),
            ]
        }
    }
}

pub(super) fn host(dir: &Path) -> Value {
    let [kernel, cpu, memory, filesystem] = details(dir);
    json!({
        "os": std::env::consts::OS,
        "kernel": kernel,
        "arch": std::env::consts::ARCH,
        "cpu_model": cpu,
        "logical_cpus": std::thread::available_parallelism().map_or(1, |count| count.get()),
        "ram_bytes": memory.parse::<u64>().unwrap_or(0),
        "filesystem": filesystem,
    })
}

pub(super) fn git(root: &Path) -> Result<Value, String> {
    let root = root.display().to_string();
    let git = |args: &[&str]| {
        stdout_of(
            Path::new("git"),
            &[&["-C", root.as_str()][..], args].concat(),
        )
    };
    Ok(json!({
        "commit": git(&["rev-parse", "HEAD"]).ok_or("git rev-parse HEAD failed")?,
        "release_tag": git(&["describe", "--tags", "--exact-match"]),
        "dirty": git(&["status", "--porcelain"]).is_some(),
    }))
}

pub(super) fn build() -> Value {
    json!({
        "profile": "release",
        "flags": ["--release", "--locked"],
        "lto": true,
        "codegen_units": 1,
        "strip": true,
        "rustc": ask("rustc", &["--version"]),
    })
}
