use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FLAG: &str = "-Cinstrument-coverage";
pub(super) const OUTPUT_ENV: &str = "LLVM_PROFILE_FILE";
const NO_FUNCTIONS: &str = "no coverage data found";

pub(super) struct Tools {
    folder: PathBuf,
}

pub(super) type Places = HashMap<String, (String, u32)>;

fn output(command: &mut Command) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{program} failed: {}", reason.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn write_wrapper(folder: &Path) -> Result<PathBuf, String> {
    let wrapper = folder.join("instrument.sh");
    let script = format!("#!/bin/bash\nexec \"$@\" {FLAG}\n");
    std::fs::write(&wrapper, script)
        .map_err(|error| format!("could not write {}: {error}", wrapper.display()))?;
    output(Command::new("chmod").arg("+x").arg(&wrapper))?;
    Ok(wrapper)
}

impl Tools {
    pub(super) fn find(root: &Path) -> Result<Self, String> {
        let args = ["--print", "target-libdir"];
        let libraries = output(Command::new("rustc").current_dir(root).args(args))?;
        let folder = Path::new(libraries.trim()).with_file_name("bin");
        if folder.join("llvm-profdata").exists() {
            Ok(Tools { folder })
        } else {
            Err("recording needs `rustup component add llvm-tools`".to_string())
        }
    }

    pub(super) fn executed(&self, profile: &Path) -> Result<Vec<String>, String> {
        let mut show = Command::new(self.folder.join("llvm-profdata"));
        let names = output(show.args(["show", "--covered"]).arg(profile))?;
        Ok(names.lines().map(str::to_string).collect())
    }

    pub(super) fn functions(&self, exe: &Path) -> Result<Places, String> {
        let mut export = Command::new(self.folder.join("llvm-cov"))
            .args([
                "export",
                "-format=lcov",
                "-num-threads=1",
                "--empty-profile",
            ])
            .arg(exe)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not run llvm-cov: {error}"))?;
        let report = export.stdout.take().ok_or("llvm-cov has no output")?;
        let places = places(BufReader::new(report))
            .map_err(|error| format!("could not read llvm-cov: {error}"))?;
        let ended = export
            .wait_with_output()
            .map_err(|error| format!("could not wait for llvm-cov: {error}"))?;
        let reason = String::from_utf8_lossy(&ended.stderr);
        if ended.status.success() || reason.contains(NO_FUNCTIONS) {
            Ok(places)
        } else {
            Err(format!("llvm-cov failed on {}: {reason}", exe.display()))
        }
    }
}

pub(super) fn places(report: impl BufRead) -> std::io::Result<Places> {
    let mut file = String::new();
    let mut places = BTreeMap::new();
    for line in report.lines() {
        let line = line?;
        if let Some(path) = line.strip_prefix("SF:") {
            file = path.to_string();
        } else if let Some((start, name)) = line
            .strip_prefix("FN:")
            .and_then(|rest| rest.split_once(','))
        {
            let name = name.rsplit(',').next().unwrap_or(name);
            if let Ok(start) = start.parse() {
                places.insert(name.to_string(), (file.clone(), start));
            }
        }
    }
    Ok(places.into_iter().collect())
}
