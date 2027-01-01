use std::path::PathBuf;

pub(crate) const REFUSED: &[(&str, &str)] = &[
    ("ws2_32", "Winsock 2: sockets"),
    ("wsock32", "Winsock 1.1: sockets"),
    (
        "mswsock",
        "Winsock extensions: overlapped and accepted sockets",
    ),
    ("winhttp", "WinHTTP: HTTP client"),
    ("wininet", "WinINet: HTTP, HTTPS and FTP client"),
    ("urlmon", "URL monikers: downloads by URL"),
    ("dnsapi", "DNS client: name resolution"),
    ("httpapi", "HTTP Server API: listening for requests"),
    ("webservices", "Windows Web Services: SOAP and HTTP client"),
];

const WINDOWS_RUNTIMES: &[&str] = &["msvcp60", "msvcp110_win"];

pub(crate) const REFUSED_RUNTIMES: &[(&str, &str)] = &[
    ("vcruntime", "Visual C++ runtime: not part of Windows"),
    ("msvcp", "Visual C++ standard library: not part of Windows"),
    ("msvcr", "Visual C++ runtime: not part of Windows"),
    (
        "concrt",
        "Visual C++ concurrency runtime: not part of Windows",
    ),
    ("vccorlib", "Visual C++ WinRT support: not part of Windows"),
    ("vcomp", "Visual C++ OpenMP runtime: not part of Windows"),
];

pub(crate) struct Import {
    pub(crate) name: String,
    pub(crate) delay: bool,
}

struct Section {
    rva: u32,
    size: u32,
    raw: u32,
}

const MAX_SECTIONS: usize = 96;
const MAX_IMPORTS: usize = 1024;
const MAX_NAME: usize = 255;

const USAGE: &str = "\
usage: cargo xtask check-pe-imports [--report] <file>...

  --report  Print the imported libraries and exit 0 even when a refused
            library is imported.
  <file>    A Windows executable or DLL (PE32 or PE32+).

Reads the import table and the delay-load import table of each file and
fails, naming every file and library, when one is on the refused list. The
list and the reason for each entry are in docs/engineering/windows-imports.md.";

fn bytes_at(data: &[u8], offset: usize, len: usize) -> Result<&[u8], String> {
    offset
        .checked_add(len)
        .and_then(|end| data.get(offset..end))
        .ok_or_else(|| {
            format!(
                "truncated PE file: {len} bytes needed at offset {offset}, file is {} bytes",
                data.len()
            )
        })
}

fn u16_at(data: &[u8], offset: usize) -> Result<u16, String> {
    Ok(u16::from_le_bytes(
        bytes_at(data, offset, 2)?.try_into().unwrap(),
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(
        bytes_at(data, offset, 4)?.try_into().unwrap(),
    ))
}

fn file_offset(sections: &[Section], rva: u32) -> Result<usize, String> {
    sections
        .iter()
        .find(|s| rva >= s.rva && rva - s.rva < s.size)
        .map(|s| (rva - s.rva) as usize + s.raw as usize)
        .ok_or_else(|| format!("malformed PE file: RVA {rva:#x} is inside no section"))
}

fn name_at(data: &[u8], sections: &[Section], rva: u32) -> Result<String, String> {
    let start = file_offset(sections, rva)?;
    let tail = data.get(start..).unwrap_or_default();
    let end = tail
        .iter()
        .take(MAX_NAME + 1)
        .position(|byte| *byte == 0)
        .ok_or_else(|| format!("malformed PE file: library name at {start} is not terminated"))?;
    std::str::from_utf8(&tail[..end])
        .map(str::to_string)
        .map_err(|_| format!("malformed PE file: library name at {start} is not text"))
}

fn record(found: &mut Vec<Import>, name: String, delay: bool) -> Result<(), String> {
    if found.len() == MAX_IMPORTS {
        return Err(format!(
            "unsupported PE file: more than {MAX_IMPORTS} imported libraries"
        ));
    }
    found.push(Import { name, delay });
    Ok(())
}

pub(crate) fn imports(data: &[u8]) -> Result<Vec<Import>, String> {
    if bytes_at(data, 0, 2)? != b"MZ" {
        return Err("not a PE file: missing MZ header".to_string());
    }
    let pe = u32_at(data, 0x3c)? as usize;
    if bytes_at(data, pe, 4)? != b"PE\0\0" {
        return Err("not a PE file: missing PE signature".to_string());
    }
    let section_count = u16_at(data, pe + 6)? as usize;
    if section_count > MAX_SECTIONS {
        return Err(format!(
            "unsupported PE file: {section_count} sections, the limit is {MAX_SECTIONS}"
        ));
    }
    let optional_size = u16_at(data, pe + 20)? as usize;
    let optional = pe + 24;
    let directories = match u16_at(data, optional)? {
        0x10b => optional + 96,
        0x20b => optional + 112,
        magic => return Err(format!("unsupported PE optional header magic {magic:#x}")),
    };
    let directory_count = u32_at(data, directories - 4)? as usize;
    let mut sections = Vec::new();
    for index in 0..section_count {
        let header = optional + optional_size + 40 * index;
        sections.push(Section {
            rva: u32_at(data, header + 12)?,
            size: u32_at(data, header + 16)?,
            raw: u32_at(data, header + 20)?,
        });
    }
    let directory = |index: usize| -> Result<Option<usize>, String> {
        let entry = directories + 8 * index;
        if index >= directory_count {
            return Ok(None);
        }
        if entry + 8 > optional + optional_size {
            return Err(format!(
                "malformed PE file: data directory {index} is outside the optional header"
            ));
        }
        match u32_at(data, entry)? {
            0 => Ok(None),
            rva => file_offset(&sections, rva).map(Some),
        }
    };
    let mut found = Vec::new();
    if let Some(mut at) = directory(1)? {
        while bytes_at(data, at, 20)?.iter().any(|byte| *byte != 0) {
            let name = name_at(data, &sections, u32_at(data, at + 12)?)?;
            record(&mut found, name, false)?;
            at += 20;
        }
    }
    if let Some(mut at) = directory(13)? {
        while bytes_at(data, at, 32)?.iter().any(|byte| *byte != 0) {
            if u32_at(data, at)? & 1 == 0 {
                return Err(
                    "unsupported PE file: delay-load descriptor uses addresses, not RVAs"
                        .to_string(),
                );
            }
            let name = name_at(data, &sections, u32_at(data, at + 4)?)?;
            record(&mut found, name, true)?;
            at += 32;
        }
    }
    Ok(found)
}

pub(crate) fn refusal(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".dll").unwrap_or(&lower);
    REFUSED
        .iter()
        .find(|(refused, _)| *refused == stem)
        .or_else(|| {
            REFUSED_RUNTIMES.iter().find(|(prefix, _)| {
                !WINDOWS_RUNTIMES.contains(&stem)
                    && stem
                        .strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            })
        })
        .map(|(_, reason)| *reason)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let report = args.iter().any(|arg| arg == "--report");
    let files: Vec<PathBuf> = args
        .iter()
        .filter(|arg| arg.as_str() != "--report")
        .map(PathBuf::from)
        .collect();
    let unknown = args
        .iter()
        .any(|arg| arg.starts_with('-') && arg != "--report");
    if files.is_empty() || unknown {
        return Err(format!("expected one or more files\n{USAGE}"));
    }
    let mut refused = Vec::new();
    for file in &files {
        let data = std::fs::read(file).map_err(|e| format!("reading {}: {e}", file.display()))?;
        let found = imports(&data).map_err(|e| format!("{}: {e}", file.display()))?;
        let delayed = found.iter().filter(|i| i.delay).count();
        println!(
            "{}: {} imported libraries ({delayed} delay-loaded)",
            file.display(),
            found.len()
        );
        for import in &found {
            let kind = if import.delay { "delay" } else { "import" };
            match refusal(&import.name) {
                Some(reason) => {
                    println!("  {kind} {} REFUSED ({reason})", import.name);
                    refused.push(format!("{} imports {}", file.display(), import.name));
                }
                None => println!("  {kind} {}", import.name),
            }
        }
    }
    if refused.is_empty() || report {
        Ok(())
    } else {
        Err(format!(
            "refused libraries imported:\n  {}",
            refused.join("\n  ")
        ))
    }
}
