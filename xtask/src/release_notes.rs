use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod body;

const USAGE: &str = "\
usage: cargo xtask release-notes [--version <x.y.z[-pre]>] [--date <YYYY-MM-DD>]
           [--dir <dir>] [--changelog <path>] [--out <path>]
           [--body <path>] [--without-macos] [--signed-windows]
           [--write | --from-changelog]

  --version  Version for the section heading: x.y.z, optionally followed by a
             SemVer prerelease such as -rc.1. Default: this workspace's version.
  --date     Release date, YYYY-MM-DD. Default: today (UTC).
  --dir      Fragment directory to read. Default: <repo>/docs/changes.
  --changelog
             Changelog to write or read. Default: <repo>/CHANGELOG.md.
  --out      Write the section here. Default: stdout.
  --body     Write the GitHub Release text here: the number of changes by kind
             and how to check a download. Fails if GitHub would refuse its
             length.
  --without-macos
             Say in the --body text that the release has no macOS files.
  --signed-windows
             Say in the --body text that the Windows files are
             Authenticode-signed. Without it the text says they are not signed.
  --write    Also splice the section into the changelog, directly below the
             Unreleased heading. Fails, changing nothing, if the changelog
             already has a section for the version.
  --from-changelog
             Take the version's section from the changelog instead of
             assembling it, as the tag build does once the release commit has
             folded the fragments. Fails if the section is missing or --dir
             still holds a fragment.

Each fragment is named for its GitHub Issue, e.g. docs/changes/issue-253.md:

  Category: Added

  One or two sentences, written for someone who uses Iqleb.

Category is one of: Added, Changed, Deprecated, Removed, Fixed, Security.
A fragment for Rust callers of the iqleb-core library preview starts with
`Library: <category>` instead and is collected under Library (preview).
docs/changes/README.md documents the convention and is not a fragment, so it
is skipped along with anything that isn't a .md file.";

const CATEGORIES: [&str; 6] = [
    "Added",
    "Changed",
    "Deprecated",
    "Removed",
    "Fixed",
    "Security",
];

const CATEGORY_KEY: &str = "Category:";

const LIBRARY_KEY: &str = "Library:";

const LIBRARY_HEADING: &str = "Library (preview)";

const UNRELEASED_HEADING: &str = "## [Unreleased]";

#[derive(Debug, PartialEq, Eq)]
struct Fragment {
    id: String,
    category: String,
    description: String,
    library: bool,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }

    let repo_root = &crate::repo_root()?;

    let mut version = env!("CARGO_PKG_VERSION").to_string();
    let mut date: Option<String> = None;
    let mut dir = repo_root.join("docs/changes");
    let mut changelog = repo_root.join("CHANGELOG.md");
    let mut out: Option<PathBuf> = None;
    let mut body_out: Option<PathBuf> = None;
    let mut macos = true;
    let mut signed_windows = false;
    let mut write_changelog = false;
    let mut from_changelog = false;

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--version" => version = value("--version")?,
            "--date" => date = Some(value("--date")?),
            "--dir" => dir = PathBuf::from(value("--dir")?),
            "--changelog" => changelog = PathBuf::from(value("--changelog")?),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--body" => body_out = Some(PathBuf::from(value("--body")?)),
            "--without-macos" => macos = false,
            "--signed-windows" => signed_windows = true,
            "--write" => write_changelog = true,
            "--from-changelog" => from_changelog = true,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    if write_changelog && from_changelog {
        return Err(format!(
            "--write and --from-changelog cannot be combined\n{USAGE}"
        ));
    }

    check_version(&version).map_err(|e| format!("{e}\n{USAGE}"))?;
    let date = match date {
        Some(d) => {
            check_date(&d).map_err(|e| format!("{e}\n{USAGE}"))?;
            d
        }
        None => today_utc(),
    };
    let existing_changelog = if write_changelog {
        let text = std::fs::read_to_string(&changelog)
            .map_err(|e| format!("reading {}: {e}", changelog.display()))?;
        if has_section(&text, &version) {
            return Err(format!(
                "{} already has a `## [{version}]` section; --write would add it twice",
                changelog.display()
            ));
        }
        Some(text)
    } else {
        None
    };

    let fragments = read_fragments(&dir)?;
    let (section, summary) = if from_changelog {
        if !fragments.is_empty() {
            let ids: Vec<&str> = fragments.iter().map(|f| f.id.as_str()).collect();
            return Err(format!(
                "{} still holds unfolded fragments ({}); fold them into {} with --write \
                 and delete them in the release commit",
                dir.display(),
                ids.join(", "),
                changelog.display()
            ));
        }
        let text = std::fs::read_to_string(&changelog)
            .map_err(|e| format!("reading {}: {e}", changelog.display()))?;
        (
            changelog_section(&text, &version)?,
            format!("Copied the {version} section of {}", changelog.display()),
        )
    } else {
        (
            render_section(&fragments, &version, &date),
            format!("Assembled {} fragment(s)", fragments.len()),
        )
    };

    match &out {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("creating {}: {e}", parent.display()))?;
                }
            }
            std::fs::write(path, &section)
                .map_err(|e| format!("writing {}: {e}", path.display()))?;
            eprintln!("{summary} into {}", path.display());
        }
        None => {
            print!("{section}");
            eprintln!("{summary}");
        }
    }

    if let Some(path) = &body_out {
        let body = body::release_body(&section, &version, macos, signed_windows)?;
        std::fs::write(path, body).map_err(|e| format!("writing {}: {e}", path.display()))?;
        eprintln!("Wrote the release body to {}", path.display());
    }

    if let Some(existing) = existing_changelog {
        let updated = splice_into_changelog(&existing, &section)?;
        std::fs::write(&changelog, &updated)
            .map_err(|e| format!("writing {}: {e}", changelog.display()))?;
        eprintln!("Added the {version} section to {}", changelog.display());
        eprintln!(
            "Now delete the fragments it consumed, in the same commit:\n  \
             git rm -q -- 'docs/changes/*.md' ':!docs/changes/README.md'"
        );
    }

    Ok(())
}

fn read_fragments(dir: &Path) -> Result<Vec<Fragment>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;

    let mut fragments = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("reading {}: {e}", dir.display()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name,
            None => continue,
        };
        let stem = match name.strip_suffix(".md") {
            Some(stem) => stem,
            None => continue,
        };
        if name.eq_ignore_ascii_case("README.md") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        fragments.push(parse_fragment(stem, &text)?);
    }

    fragments.sort_by_key(|f| sort_key(&f.id));
    reject_duplicates(&fragments)?;
    Ok(fragments)
}

fn reject_duplicates(fragments: &[Fragment]) -> Result<(), String> {
    for (i, a) in fragments.iter().enumerate() {
        if let Some(b) = fragments[i + 1..].iter().find(|b| {
            b.library == a.library && b.category == a.category && b.description == a.description
        }) {
            return Err(format!(
                "fragments {}.md and {}.md have the same description; keep one entry per change",
                a.id.to_lowercase(),
                b.id.to_lowercase()
            ));
        }
    }
    Ok(())
}

fn parse_fragment(stem: &str, text: &str) -> Result<Fragment, String> {
    let mut lines = text.lines().skip_while(|l| l.trim().is_empty());

    let header = lines
        .next()
        .ok_or_else(|| format!("{stem}.md is empty; it needs a Category line and a sentence"))?
        .trim();
    let (library, raw_category) = [(false, CATEGORY_KEY), (true, LIBRARY_KEY)]
        .into_iter()
        .find_map(|(library, key)| {
            let head = header.get(..key.len())?;
            head.eq_ignore_ascii_case(key)
                .then(|| (library, header[key.len()..].trim()))
        })
        .ok_or_else(|| {
            format!(
                "{stem}.md must start with a `{CATEGORY_KEY} <category>` or \
                 `{LIBRARY_KEY} <category>` line, got '{header}'\n{USAGE}"
            )
        })?;
    let category = CATEGORIES
        .iter()
        .find(|c| c.eq_ignore_ascii_case(raw_category))
        .ok_or_else(|| {
            format!(
                "{stem}.md has category '{raw_category}', which is not one of: {}",
                CATEGORIES.join(", ")
            )
        })?;

    let description = lines.collect::<Vec<_>>().join(" ");
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.is_empty() {
        return Err(format!(
            "{stem}.md has a category but no description; add a sentence or two \
             describing the change for someone who uses Iqleb"
        ));
    }

    Ok(Fragment {
        id: stem.to_ascii_uppercase(),
        category: (*category).to_string(),
        description,
        library,
    })
}

fn render_section(fragments: &[Fragment], version: &str, date: &str) -> String {
    let mut by_category: BTreeMap<usize, Vec<&Fragment>> = BTreeMap::new();
    let mut library: BTreeMap<usize, Vec<&Fragment>> = BTreeMap::new();
    for fragment in fragments {
        let index = CATEGORIES
            .iter()
            .position(|c| *c == fragment.category)
            .expect("category is canonicalized at parse time");
        let groups = if fragment.library {
            &mut library
        } else {
            &mut by_category
        };
        groups.entry(index).or_default().push(fragment);
    }

    let mut section = format!("## [{version}] - {date}\n");
    if by_category.is_empty() && library.is_empty() {
        section.push_str("\n_No user-facing changes._\n");
        return section;
    }
    for (index, group) in &by_category {
        section.push_str(&format!("\n### {}\n\n", CATEGORIES[*index]));
        for fragment in group {
            section.push_str(&format!("- {} ({})\n", fragment.description, fragment.id));
        }
    }
    if !library.is_empty() {
        section.push_str(&format!("\n### {LIBRARY_HEADING}\n\n"));
    }
    for fragment in library.values().flatten() {
        section.push_str(&format!(
            "- {}: {} ({})\n",
            fragment.category, fragment.description, fragment.id
        ));
    }
    section
}

fn splice_into_changelog(changelog: &str, section: &str) -> Result<String, String> {
    let unreleased = changelog.find(UNRELEASED_HEADING).ok_or_else(|| {
        format!("the changelog has no `{UNRELEASED_HEADING}` heading to insert below")
    })?;
    let after_heading = unreleased + UNRELEASED_HEADING.len();

    let insert_at = changelog[after_heading..]
        .match_indices("\n## ")
        .next()
        .map(|(offset, _)| after_heading + offset + 1)
        .unwrap_or(changelog.len());

    let mut out = String::with_capacity(changelog.len() + section.len() + 2);
    out.push_str(changelog[..insert_at].trim_end());
    out.push_str("\n\n");
    out.push_str(section);
    let rest = changelog[insert_at..].trim_start();
    if !rest.is_empty() {
        out.push('\n');
        out.push_str(rest);
    }
    Ok(out)
}

fn has_section(changelog: &str, version: &str) -> bool {
    let heading = format!("## [{version}]");
    changelog.lines().any(|line| line.starts_with(&heading))
}

fn changelog_section(changelog: &str, version: &str) -> Result<String, String> {
    let heading = format!("## [{version}]");
    let mut lines = changelog
        .lines()
        .skip_while(|line| !line.starts_with(&heading));
    let first = lines.next().ok_or_else(|| {
        format!(
            "the changelog has no `{heading}` section; fold the fragments into it with \
             --write in the release commit"
        )
    })?;
    let mut section = format!("{first}\n");
    for line in lines.take_while(|line| !line.starts_with("## ")) {
        section.push_str(line);
        section.push('\n');
    }
    Ok(format!("{}\n", section.trim_end()))
}

fn sort_key(id: &str) -> String {
    const WIDTH: usize = 12;
    let mut key = String::with_capacity(id.len() + WIDTH);
    let mut digits = String::new();
    for ch in id.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        if !digits.is_empty() {
            key.push_str(&format!("{digits:0>WIDTH$}"));
            digits.clear();
        }
        key.extend(ch.to_lowercase());
    }
    if !digits.is_empty() {
        key.push_str(&format!("{digits:0>WIDTH$}"));
    }
    key
}

pub(crate) fn exit_code(message: &str) -> u8 {
    if message.ends_with(USAGE) {
        2
    } else {
        1
    }
}

fn check_version(version: &str) -> Result<(), String> {
    let numeric = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
    };
    let identifier = |part: &str| {
        part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && (!part.bytes().all(|b| b.is_ascii_digit()) || numeric(part))
    };
    let (core, prerelease) = match version.split_once('-') {
        Some((core, prerelease)) => (core, Some(prerelease)),
        None => (version, None),
    };
    let valid = core.split('.').count() == 3
        && core.split('.').all(numeric)
        && prerelease.is_none_or(|text| text.split('.').all(identifier));
    if valid {
        Ok(())
    } else {
        Err(format!(
            "--version must be x.y.z or x.y.z-<prerelease>, got '{version}'"
        ))
    }
}

fn check_date(date: &str) -> Result<(), String> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit());
    let real = shaped && {
        let year: u32 = date[..4].parse().unwrap_or(0);
        let month: u32 = date[5..7].parse().unwrap_or(0);
        let day: u32 = date[8..].parse().unwrap_or(0);
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (1..=12).contains(&month) && (1..=days).contains(&day)
    };
    if real {
        Ok(())
    } else {
        Err(format!(
            "--date must be a real date, YYYY-MM-DD, got '{date}'"
        ))
    }
}

fn today_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    crate::fuzz_smoke::civil_date(secs)
}

#[cfg(test)]
mod tests;
