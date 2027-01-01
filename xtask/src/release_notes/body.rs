const GITHUB_BODY_LIMIT: usize = 125_000;

pub(super) fn release_body(
    section: &str,
    version: &str,
    macos: bool,
    signed_windows: bool,
) -> Result<String, String> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for line in section.lines() {
        if let Some(heading) = line.strip_prefix("### ") {
            counts.push((heading, 0));
        } else if line.starts_with("- ") {
            if let Some((_, count)) = counts.last_mut() {
                *count += 1;
            }
        }
    }
    let changes: String = counts
        .iter()
        .map(|(heading, count)| format!("- {heading}: {count}\n"))
        .collect();
    let (platforms, macos_signing) = if macos {
        (
            "Windows x64, Linux x64 and macOS 13 or later (Apple silicon and Intel).",
            " The macOS files are signed with a Developer ID and notarized by Apple.",
        )
    } else {
        (
            "Windows x64 and Linux x64. This release has no macOS files.",
            "",
        )
    };
    let windows_signing = if signed_windows {
        "The Windows files are Authenticode-signed."
    } else {
        "**The Windows files are not signed.** Windows may warn you before it runs them, and a PC with Smart App Control turned on may refuse to run them."
    };
    within_limit(format!(
        "Iqleb {version} for {platforms}\n\
         \n\
         Changes in this release, by kind:\n\
         \n\
         {changes}\
         \n\
         Every change is listed in `iqleb-changes.md`, attached below.\n\
         \n\
         {windows_signing}{macos_signing} Check a download against `SHA256SUMS` before running it:\n\
         \n\
         ```\n\
         sha256sum -c SHA256SUMS\n\
         Get-FileHash <file> -Algorithm SHA256\n\
         ```\n\
         \n\
         The first command is for Linux, macOS and Git Bash. The second is for PowerShell: compare its result with the file's line in `SHA256SUMS`.\n\
         \n\
         `docs/engineering/releases.md` describes each file and how to verify it.\n"
    ))
}

pub(super) fn within_limit(body: String) -> Result<String, String> {
    let length = body.chars().count();
    if length > GITHUB_BODY_LIMIT {
        return Err(format!(
            "the release body has {length} characters; GitHub accepts {GITHUB_BODY_LIMIT}"
        ));
    }
    Ok(body)
}
