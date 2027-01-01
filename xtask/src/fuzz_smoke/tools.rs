use std::ffi::OsString;
use std::io::ErrorKind;
use std::process::{Command, Stdio};

pub(crate) const INSTALL_NIGHTLY: &str = "rustup toolchain install nightly --profile minimal";
pub(crate) const INSTALL_CARGO_FUZZ: &str = "cargo install cargo-fuzz --locked";

pub(crate) const SANITIZER_RUNTIME: &str = "clang_rt.asan_dynamic-x86_64.dll";
pub(crate) const WINDOWS_LINKER: &str = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER";
const BUILD_ERROR_LINES: usize = 10;
const LIBRARY_NOT_FOUND: &str = "STATUS_DLL_NOT_FOUND";
const LIBRARY_NOT_FOUND_CODE: &str = "0xc0000135";

pub(crate) fn missing_runtime_message(target: &str, output: &str) -> Option<String> {
    let lowered = output.to_ascii_lowercase();
    (output.contains(LIBRARY_NOT_FOUND) || lowered.contains(LIBRARY_NOT_FOUND_CODE)).then(|| {
        format!(
            "{target} was built but Windows could not start it: a library it needs is not on \
             PATH ({LIBRARY_NOT_FOUND}). A sanitizer build needs {SANITIZER_RUNTIME}, which the \
             MSVC build tools install under VC\\Tools\\MSVC\\<version>\\bin\\Hostx64\\x64; add \
             that folder to PATH and run again"
        )
    })
}

pub(crate) fn build_errors(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.starts_with("error")
                || line.starts_with("Error:")
                || line.contains(": error: ")
                || line.contains("error C")
                || line.contains(" LNK")
        })
        .take(BUILD_ERROR_LINES)
        .map(|line| format!("\n  {line}"))
        .collect()
}

pub(crate) fn windows_linker(chosen: Option<OsString>) -> OsString {
    chosen.unwrap_or_else(|| "link.exe".into())
}

pub(crate) fn linker_hint(windows: bool) -> String {
    if windows {
        format!(" with {WINDOWS_LINKER} set to link.exe")
    } else {
        String::new()
    }
}

pub(crate) fn cargo_program() -> String {
    std::env::var("IQLEB_FUZZ_CARGO").unwrap_or_else(|_| "cargo".to_string())
}

pub(crate) fn fuzz_command(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env("RUSTUP_TOOLCHAIN", "nightly")
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("CARGO_TERM_COLOR", "never")
        .env(
            WINDOWS_LINKER,
            windows_linker(std::env::var_os(WINDOWS_LINKER)),
        )
        .env_remove("CARGO")
        .env_remove("RUSTC")
        .env_remove("RUSTDOC")
        .stdin(Stdio::null());
    command
}

pub(crate) fn missing_tools_message(nightly: bool, cargo_fuzz: bool) -> Option<String> {
    let mut lines = Vec::new();
    if !nightly {
        lines.push(format!("  {INSTALL_NIGHTLY}"));
    }
    if !cargo_fuzz {
        lines.push(format!("  {INSTALL_CARGO_FUZZ}"));
    }
    (!lines.is_empty()).then(|| {
        format!(
            "fuzz-smoke needs the nightly toolchain and cargo-fuzz (developer tools, not product \
             dependencies). Install the missing ones with:\n{}",
            lines.join("\n")
        )
    })
}

pub(crate) fn probe(program: &str) -> Option<String> {
    let succeeds = |mut command: Command| match command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => Ok(status.success()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("fuzz-smoke could not start {program}: {error}")),
    };
    let mut nightly = fuzz_command(program);
    nightly.arg("--version");
    let mut fuzz = fuzz_command(program);
    fuzz.args(["fuzz", "--version"]);
    succeeds(nightly)
        .and_then(|nightly| Ok((nightly, succeeds(fuzz)?)))
        .map_or_else(Some, |(nightly, fuzz)| missing_tools_message(nightly, fuzz))
}
