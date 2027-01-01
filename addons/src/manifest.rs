use std::collections::{BTreeMap, HashSet};
use std::fmt;

use iqleb_formats::{addon_route, AddonRoute};

use crate::{clean, Json};

pub const MAX_MANIFEST_BYTES: u64 = 262_144;
const PROTOCOL: u32 = 1;
pub const PLATFORMS: [&str; 6] = [
    "linux-x86_64",
    "linux-aarch64",
    "windows-x86_64",
    "windows-aarch64",
    "macos-x86_64",
    "macos-aarch64",
];
const DEVICE_NAMES: [&str; 4] = ["con", "prn", "aux", "nul"];

pub fn current_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub homepage: Option<String>,
    pub version: String,
    pub executable: BTreeMap<String, String>,
    pub files: BTreeMap<String, String>,
    pub routes: Vec<ManifestRoute>,
    pub licence: String,
    pub licence_file: String,
    pub patent_note: String,
    pub program: Option<Program>,
    pub deterministic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestRoute {
    pub input: String,
    pub output: String,
    pub options: Vec<String>,
    pub inspect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub purpose: String,
    pub version_args: Vec<String>,
    pub min_version: [u32; 3],
    pub below_version: Option<[u32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    Unreadable(String),
    Invalid { key: String, reason: String },
    NeedsNewerIqleb,
    NeedsNewerAddon,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Unreadable(reason) => write!(f, "addon.json cannot be used: {reason}"),
            ManifestError::Invalid { key, reason } => {
                write!(f, "'{key}' in addon.json is not valid: {reason}")
            }
            ManifestError::NeedsNewerIqleb => f.write_str("it needs a newer Iqleb"),
            ManifestError::NeedsNewerAddon => f.write_str(
                "it speaks only an old protocol; a newer version of the add-on is needed",
            ),
        }
    }
}

type Checked<T> = Result<T, ManifestError>;

fn invalid<T>(key: &str, reason: &str) -> Checked<T> {
    Err(ManifestError::Invalid {
        key: key.to_string(),
        reason: reason.to_string(),
    })
}

struct Reader<'a> {
    object: &'a Json,
    prefix: &'static str,
}

impl<'a> Reader<'a> {
    fn path(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    fn refuse<T>(&self, key: &str, reason: &str) -> Checked<T> {
        invalid(&self.path(key), reason)
    }

    fn value(&self, key: &str) -> Checked<&'a Json> {
        match self.object.get(key) {
            Some(value) => Ok(value),
            None => self.refuse(key, "it is missing"),
        }
    }

    fn raw_text(&self, key: &str, max: usize) -> Checked<&'a str> {
        match self.value(key)?.text() {
            Some(text) if (1..=max).contains(&text.chars().count()) => Ok(text),
            _ => self.refuse(key, &format!("it must be text of 1 to {max} characters")),
        }
    }

    fn shown_text(&self, key: &str, max: usize) -> Checked<String> {
        let text = clean(self.raw_text(key, max)?);
        if text.trim().is_empty() {
            return self.refuse(key, "it has no visible character");
        }
        Ok(text)
    }

    fn list(&self, key: &str, max: usize) -> Checked<&'a [Json]> {
        match self.value(key)?.list() {
            Some(items) if (1..=max).contains(&items.len()) => Ok(items),
            _ => self.refuse(key, &format!("it must be a list of 1 to {max} entries")),
        }
    }

    fn bool(&self, key: &str) -> Checked<bool> {
        match self.value(key)?.bool() {
            Some(value) => Ok(value),
            None => self.refuse(key, "it must be true or false"),
        }
    }
}

impl Manifest {
    pub fn name_and_id(&self) -> String {
        format!("{} ({})", self.name, self.id)
    }

    pub fn read(bytes: &[u8], folder: &str) -> Checked<Manifest> {
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(ManifestError::Unreadable(format!(
                "it has more than {MAX_MANIFEST_BYTES} bytes"
            )));
        }
        let object = Json::parse(bytes).map_err(ManifestError::Unreadable)?;
        let top = Reader {
            object: &object,
            prefix: "",
        };
        match top.value("manifest")?.whole() {
            Some(1) => {}
            Some(version) if version > 1 => return Err(ManifestError::NeedsNewerIqleb),
            _ => return invalid("manifest", "it must be 1"),
        }
        let id = top.raw_text("id", 40)?;
        if !is_id(id) {
            return invalid("id", "it must be 3 to 40 of a to z, 0 to 9 and '-', start and end with a letter or digit, and not be a device name");
        }
        if id != folder {
            return invalid("id", "it is not the name of the add-on's folder");
        }
        let version = top.raw_text("version", 64)?;
        if !is_semantic_version(version) {
            return invalid("version", "it must have the form 1.2.3");
        }
        let protocols = read_protocols(&top)?;
        let files = read_files(&top)?;
        let licence_file = top.raw_text("licenceFile", 100)?;
        if !files.contains_key(licence_file) {
            return invalid("licenceFile", "it is not listed in 'files'");
        }
        let manifest = Manifest {
            id: id.to_string(),
            name: top.shown_text("name", 80)?,
            publisher: top.shown_text("publisher", 80)?,
            homepage: match object.get("homepage") {
                None => None,
                Some(_) => Some(top.shown_text("homepage", 200)?),
            },
            version: version.to_string(),
            executable: read_executables(&top, &files)?,
            routes: read_routes(&top)?,
            licence: top.shown_text("licence", 100)?,
            licence_file: licence_file.to_string(),
            patent_note: top.shown_text("patentNote", 600)?,
            program: read_permissions(&top)?,
            deterministic: top.bool("deterministic")?,
            files,
        };
        if protocols.contains(&PROTOCOL) {
            Ok(manifest)
        } else if protocols.iter().all(|&version| version > PROTOCOL) {
            Err(ManifestError::NeedsNewerIqleb)
        } else {
            Err(ManifestError::NeedsNewerAddon)
        }
    }

    pub fn used_routes(&self) -> impl Iterator<Item = (&ManifestRoute, &'static AddonRoute)> {
        self.routes
            .iter()
            .filter_map(|route| Some((route, addon_route(&route.input, &route.output)?)))
    }

    pub fn unused_routes(&self) -> impl Iterator<Item = &ManifestRoute> {
        self.routes
            .iter()
            .filter(|route| addon_route(&route.input, &route.output).is_none())
    }

    pub fn executable_here(&self) -> Option<&str> {
        self.executable.get(&current_platform()).map(String::as_str)
    }
}

pub(crate) fn is_id(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        && !id.starts_with('-')
        && !id.ends_with('-')
        && !is_device_name(id)
}

fn is_device_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    DEVICE_NAMES.contains(&name.as_str())
        || ["com", "lpt"].iter().any(|port| {
            name.strip_prefix(port)
                .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
        })
}

fn is_file_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.eq_ignore_ascii_case("addon.json")
        && !is_device_name(name.split('.').next().unwrap_or_default())
}

fn is_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

fn is_number(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text.len() == 1 || !text.starts_with('0'))
}

fn is_semantic_version(version: &str) -> bool {
    let word = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let (rest, build) = match version.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (version, None),
    };
    let (core, pre) = match rest.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (rest, None),
    };
    core.split('.').count() == 3
        && core.split('.').all(is_number)
        && build.is_none_or(|build| build.split('.').all(word))
        && pre.is_none_or(|pre| {
            pre.split('.').all(|part| {
                word(part) && (!part.bytes().all(|byte| byte.is_ascii_digit()) || is_number(part))
            })
        })
}

fn read_protocols(top: &Reader) -> Checked<Vec<u32>> {
    let mut protocols = Vec::new();
    for item in top.list("protocol", 16)? {
        match item.whole() {
            Some(version @ 1..=65_535) if !protocols.contains(&(version as u32)) => {
                protocols.push(version as u32);
            }
            _ => {
                return top.refuse(
                    "protocol",
                    "it must hold different numbers from 1 to 65,535",
                );
            }
        }
    }
    Ok(protocols)
}

fn read_files(top: &Reader) -> Checked<BTreeMap<String, String>> {
    let entries = match top.value("files")?.object() {
        Some(entries) if (1..=256).contains(&entries.len()) => entries,
        _ => return top.refuse("files", "it must be an object of 1 to 256 files"),
    };
    let mut folded = HashSet::new();
    let mut files = BTreeMap::new();
    for (name, hash) in entries {
        if !is_file_name(name) {
            return top.refuse("files", "a file name in it is not allowed");
        }
        if !folded.insert(name.to_ascii_lowercase()) {
            return top.refuse("files", "two names differ only in the case of letters");
        }
        let hash = hash.text().filter(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
        let Some(hash) = hash else {
            return top.refuse(
                "files",
                "a hash in it is not 64 digits of 0 to 9 and a to f",
            );
        };
        files.insert(name.clone(), hash.to_string());
    }
    Ok(files)
}

fn read_executables(
    top: &Reader,
    files: &BTreeMap<String, String>,
) -> Checked<BTreeMap<String, String>> {
    let Some(entries) = top.value("executable")?.object() else {
        return top.refuse("executable", "it must be an object");
    };
    let mut executables = BTreeMap::new();
    for (platform, name) in entries {
        if !PLATFORMS.contains(&platform.as_str()) {
            continue;
        }
        match name.text() {
            Some(name) if files.contains_key(name) => {
                executables.insert(platform.clone(), name.to_string());
            }
            _ => return top.refuse("executable", "a file in it is not listed in 'files'"),
        }
    }
    if executables.is_empty() {
        return top.refuse("executable", "it names no known platform");
    }
    Ok(executables)
}

fn read_routes(top: &Reader) -> Checked<Vec<ManifestRoute>> {
    let mut seen = HashSet::new();
    let mut routes = Vec::new();
    for item in top.list("routes", 256)? {
        let name = |key: &str| {
            item.get(key)
                .and_then(Json::text)
                .filter(|name| is_name(name))
                .map(str::to_string)
        };
        let (Some(input), Some(output)) = (name("input"), name("output")) else {
            return top.refuse(
                "routes",
                "a route needs an 'input' and an 'output' format name",
            );
        };
        if !seen.insert((input.clone(), output.clone())) {
            return top.refuse("routes", "a route is listed twice");
        }
        let mut options: Vec<String> = Vec::new();
        match item.get("options").map(Json::list) {
            None => {}
            Some(Some(list)) if list.len() <= 16 => {
                for option in list {
                    match option.text() {
                        Some(name) if is_name(name) && !options.iter().any(|o| o == name) => {
                            options.push(name.to_string());
                        }
                        _ => return top.refuse("routes", "an option name in it is not allowed"),
                    }
                }
            }
            _ => return top.refuse("routes", "'options' must be a list of at most 16 names"),
        }
        let inspect = match item.get("inspect").map(Json::bool) {
            None => false,
            Some(Some(value)) => value,
            Some(None) => return top.refuse("routes", "'inspect' must be true or false"),
        };
        routes.push(ManifestRoute {
            input,
            output,
            options,
            inspect,
        });
    }
    Ok(routes)
}

fn read_permissions(top: &Reader) -> Checked<Option<Program>> {
    let object = top.value("permissions")?;
    let Some(entries) = object.object() else {
        return top.refuse("permissions", "it must be an object");
    };
    if entries
        .iter()
        .any(|(key, _)| key != "network" && key != "program")
    {
        return top.refuse(
            "permissions",
            "it asks for something this Iqleb does not know",
        );
    }
    let permissions = Reader {
        object,
        prefix: "permissions.",
    };
    if permissions.bool("network")? {
        return permissions.refuse("network", "no add-on may use the network");
    }
    match object.get("program") {
        None => Ok(None),
        Some(program) => read_program(&permissions, program).map(Some),
    }
}

fn read_program(permissions: &Reader, object: &Json) -> Checked<Program> {
    const KEYS: [&str; 5] = [
        "name",
        "purpose",
        "versionArgs",
        "minVersion",
        "belowVersion",
    ];
    match object.object() {
        Some(entries) if entries.iter().all(|(key, _)| KEYS.contains(&key.as_str())) => {}
        _ => {
            return permissions.refuse(
                "program",
                "it must be an object with only the keys this Iqleb knows",
            )
        }
    }
    let program = Reader {
        object,
        prefix: "permissions.program.",
    };
    let mut version_args = Vec::new();
    for argument in program.list("versionArgs", 8)? {
        match argument.text() {
            Some(text) if (1..=100).contains(&text.chars().count()) && !text.contains('\0') => {
                version_args.push(text.to_string());
            }
            _ => {
                return program.refuse("versionArgs", "each must be text of 1 to 100 characters");
            }
        }
    }
    let version = |key: &str| {
        let parsed = program.value(key)?.text().and_then(program_version);
        match parsed {
            Some(version) => Ok(version),
            None => program.refuse(key, "it must have the form 1.2 or 1.2.3"),
        }
    };
    let min_version = version("minVersion")?;
    let below_version = match object.get("belowVersion") {
        None => None,
        Some(_) => Some(version("belowVersion")?),
    };
    if below_version.is_some_and(|below| below <= min_version) {
        return program.refuse("belowVersion", "it must be higher than 'minVersion'");
    }
    Ok(Program {
        name: program.shown_text("name", 80)?,
        purpose: program.shown_text("purpose", 200)?,
        version_args,
        min_version,
        below_version,
    })
}

fn program_version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<&str> = text.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut version = [0; 3];
    for (slot, part) in version.iter_mut().zip(parts) {
        *slot = is_number(part)
            .then(|| part.parse().ok())
            .flatten()
            .filter(|&number| number <= 999_999)?;
    }
    Some(version)
}
