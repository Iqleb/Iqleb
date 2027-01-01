const SLOWEST_COUNT: usize = 5;
pub(super) const SLOWEST_PREFIX: &str = "      slowest: ";

#[derive(Debug, Default)]
pub(super) struct Timing {
    build_secs: Option<f64>,
    running: Option<Binary>,
    package: Option<String>,
    integration_seen: bool,
    recorded: bool,
    binaries: Vec<(Binary, f64)>,
}

#[derive(Debug, Clone)]
struct Binary {
    name: String,
    package: Option<String>,
}

impl Timing {
    pub(super) fn push_line(&mut self, line: &str, at_secs: f64) {
        let trimmed = line.trim();
        if trimmed.starts_with("Finished ") {
            self.build_secs.get_or_insert(at_secs);
        } else if let Some(rest) = trimmed.strip_prefix("Running ") {
            self.start_running(rest);
        } else if let Some(rest) = trimmed.strip_prefix("Doc-tests ") {
            self.start_binary(format!("doc-tests {rest}"), None);
        } else if trimmed.starts_with("test result: ") {
            self.record(finished_in(trimmed));
        }
    }

    pub(super) fn set_package(&mut self, package: &str) {
        self.package = Some(package.replace('-', "_"));
        self.integration_seen = false;
    }

    fn start_running(&mut self, rest: &str) {
        let name = binary_name(rest);
        if !rest.starts_with("unittests ") {
            self.integration_seen = true;
            return self.start_binary(name, self.package.clone());
        }
        if self.integration_seen || self.package.is_none() || is_lib(rest) {
            self.package = Some(name.clone());
            self.integration_seen = false;
        }
        self.start_binary(name, None);
    }

    fn start_binary(&mut self, name: String, package: Option<String>) {
        self.running = Some(Binary { name, package });
        self.recorded = false;
    }

    fn record(&mut self, secs: Option<f64>) {
        let (Some(binary), Some(secs)) = (&self.running, secs) else {
            return;
        };
        match self.binaries.last_mut() {
            Some(last) if self.recorded => last.1 = secs,
            _ => self.binaries.push((binary.clone(), secs)),
        }
        self.recorded = true;
    }

    pub(super) fn after_prebuild(mut self, prebuild_secs: f64) -> Self {
        self.build_secs = self.build_secs.map(|secs| secs + prebuild_secs);
        self
    }

    pub(super) fn build_secs(&self) -> Option<f64> {
        self.build_secs
    }

    pub(super) fn slowest_lines(&self) -> Vec<String> {
        let mut sorted: Vec<&(Binary, f64)> = self.binaries.iter().collect();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
        sorted
            .into_iter()
            .take(SLOWEST_COUNT)
            .map(|(binary, secs)| format!("{SLOWEST_PREFIX}{} {secs:.1} s", self.label(binary)))
            .collect()
    }

    fn label(&self, binary: &Binary) -> String {
        let shared = self
            .binaries
            .iter()
            .filter(|(other, _)| other.name == binary.name)
            .count()
            > 1;
        match &binary.package {
            Some(package) if shared => format!("{package}/{}", binary.name),
            _ => binary.name.clone(),
        }
    }
}

pub(super) fn elapsed_label(total_secs: f64, build_secs: Option<f64>) -> String {
    match build_secs {
        Some(build) => {
            let build = build.min(total_secs);
            format!(
                "{total_secs:.1}s: build {build:.1}s, run {:.1}s",
                total_secs - build
            )
        }
        None => format!("{total_secs:.1}s"),
    }
}

fn binary_name(rest: &str) -> String {
    let Some(path) = rest
        .strip_suffix(')')
        .and_then(|rest| rest.rfind(" (").map(|start| &rest[start + 2..]))
    else {
        return rest.to_string();
    };
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = file.strip_suffix(".exe").unwrap_or(file);
    match stem.rsplit_once('-') {
        Some((name, hash)) if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
            name.to_string()
        }
        _ => stem.to_string(),
    }
}

fn is_lib(rest: &str) -> bool {
    rest.split_once(" (")
        .is_some_and(|(source, _)| source.ends_with("/lib.rs") || source.ends_with("\\lib.rs"))
}

fn finished_in(line: &str) -> Option<f64> {
    let (_, tail) = line.rsplit_once("finished in ")?;
    tail.strip_suffix('s')?.parse().ok()
}
