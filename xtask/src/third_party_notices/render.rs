use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use super::collect::{is_copyright_line, read_text, texts};
use super::frontend;
use super::graph::{shipped, Package, TARGETS};

const BUNDLED_PROSE: &str = "docs/legal/bundled-notices.md";
const MPL: &str = "MPL-2.0";
const BUNDLED_C: [(&str, &str, &[&str]); 4] = [
    ("bzip2-sys", "bzip2", &["bzip2-1.0.8/LICENSE"]),
    ("libsqlite3-sys", "SQLite", &[]),
    (
        "liblzma-sys",
        "liblzma (XZ Utils, 0BSD)",
        &["xz/COPYING.0BSD"],
    ),
    ("zstd-sys", "zstd", &["zstd/LICENSE"]),
];

struct Group {
    text: String,
    members: BTreeMap<(String, String), BTreeSet<String>>,
}

fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    "`".repeat((longest + 1).max(3))
}

fn block(out: &mut String, text: &str) {
    let fence = fence(text);
    let body: Vec<&str> = text.trim_matches('\n').lines().map(str::trim_end).collect();
    let _ = writeln!(out, "{fence}text\n{}\n{fence}\n", body.join("\n"));
}

fn groups(packages: &[Package]) -> Result<(Vec<Group>, Vec<&Package>), String> {
    let mut by_key: BTreeMap<String, Group> = BTreeMap::new();
    let mut without = Vec::new();
    for package in packages {
        let collected = texts(package)?;
        let mut any = false;
        for (_, text) in &collected.licenses {
            let (copyright, body): (Vec<&str>, Vec<&str>) =
                text.lines().partition(|line| is_copyright_line(line));
            let body = body.join("\n");
            let key = body.split_whitespace().collect::<Vec<_>>().join(" ");
            if key.is_empty() {
                continue;
            }
            any = true;
            let group = by_key.entry(key).or_insert_with(|| Group {
                text: body.clone(),
                members: BTreeMap::new(),
            });
            group
                .members
                .entry((package.name.clone(), package.version.clone()))
                .or_default()
                .extend(copyright.iter().map(|line| line.trim().to_string()));
        }
        if !any {
            without.push(package);
        }
    }
    let mut groups: Vec<Group> = by_key.into_values().collect();
    groups.sort_by(|a, b| {
        b.members
            .len()
            .cmp(&a.members.len())
            .then_with(|| a.text.cmp(&b.text))
    });
    Ok((groups, without))
}

fn mpl_section(out: &mut String, packages: &[Package]) {
    out.push_str("## MPL-2.0 source availability\n\n");
    out.push_str(
        "The packages below are licensed under the Mozilla Public License 2.0. Iqleb \
         links them unmodified at the pinned versions. The Source Code Form of each is \
         available from the URLs given, and under the MPL-2.0 text reproduced in the \
         licence section of this file.\n\n",
    );
    for p in packages
        .iter()
        .filter(|p| p.license.as_deref().is_some_and(|l| l.contains(MPL)))
    {
        let (n, v) = (&p.name, &p.version);
        let _ = write!(
            out,
            "- `{n}` {v}: <https://crates.io/crates/{n}/{v}>, <https://static.crates.io/crates/{n}/{n}-{v}.crate>"
        );
        if let Some(repository) = &p.repository {
            let _ = write!(out, ", <{repository}>");
        }
        out.push('\n');
    }
    out.push('\n');
}

fn bundled_c(out: &mut String, packages: &[Package]) -> Result<(), String> {
    out.push_str("## C libraries bundled by -sys crates\n\n");
    for (package, library, files) in BUNDLED_C {
        let Some(p) = packages.iter().find(|p| p.name == package) else {
            continue;
        };
        let _ = writeln!(
            out,
            "### {library} (bundled by `{} {}`)\n",
            p.name, p.version
        );
        if files.is_empty() {
            out.push_str("Public domain; see the SQLite section above.\n");
        }
        for file in files {
            block(out, &read_text(&p.dir.join(file))?);
        }
        out.push('\n');
    }
    Ok(())
}

fn assets(out: &mut String, root: &Path) -> Result<(), String> {
    out.push_str("## Fonts, icons and bundled assets\n\n");
    for (dir, suffix) in [("core/fonts", "-OFL.txt"), ("public/licenses", ".txt")] {
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
            .map_err(|e| format!("{dir}: {e}"))?
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(suffix))
            .collect();
        names.sort();
        for name in names {
            let _ = writeln!(out, "### `{dir}/{name}`\n");
            block(out, &read_text(&root.join(dir).join(&name))?);
        }
    }
    Ok(())
}

fn licence_sections(out: &mut String, label: &str, groups: &[Group]) {
    for (index, group) in groups.iter().enumerate() {
        let title = group
            .text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        let title: String = title
            .trim()
            .chars()
            .take(70)
            .collect::<String>()
            .trim_end()
            .to_string();
        let _ = writeln!(out, "### {label} {}: {title}\n", index + 1);
        block(out, &group.text);
        out.push_str("Used by:\n\n");
        for ((name, version), copyright) in &group.members {
            let lines: Vec<&str> = copyright.iter().map(String::as_str).collect();
            if lines.is_empty() {
                let _ = writeln!(out, "- `{name}` {version}");
            } else {
                let _ = writeln!(out, "- `{name}` {version}: {}", lines.join(" / "));
            }
        }
        out.push('\n');
    }
}

pub(super) const FRONTEND_HEADING: &str = "## Frontend packages bundled in the desktop webview";
pub(super) const PACKAGE_SET_PREFIX: &str = "Package set: ";

fn package_line(out: &mut String, p: &Package) {
    let license = p.license.as_deref().unwrap_or("no licence declared");
    let _ = write!(out, "- `{}` {}: {license}", p.name, p.version);
    if let Some(repository) = &p.repository {
        let _ = write!(out, ", <{repository}>");
    }
    out.push('\n');
}

fn frontend_section(out: &mut String, root: &Path, with_texts: bool) -> Result<(), String> {
    let set: Vec<String> = frontend::closure(root)?
        .iter()
        .map(|(name, version)| format!("{name}@{version}"))
        .collect();
    let _ = write!(
        out,
        "{FRONTEND_HEADING}\n\nThe production dependencies of `pnpm-lock.yaml` and their own \
         production dependencies ({} packages), which the frontend build bundles into `dist`. \
         Development-only packages are not listed. Each licence text is read from the installed \
         package.\n\n{PACKAGE_SET_PREFIX}{}\n\n",
        set.len(),
        set.join(", ")
    );
    if !with_texts {
        return Ok(());
    }
    let packages = frontend::shipped(root)?;
    let (groups, without) = groups(&packages)?;
    for p in &packages {
        package_line(out, p);
    }
    out.push('\n');
    licence_sections(out, "Frontend licence text", &groups);
    for p in without {
        let _ = writeln!(
            out,
            "`{}` {} ships no licence file in its installed package; unresolved review item.\n",
            p.name, p.version
        );
    }
    Ok(())
}

pub(super) fn document(root: &Path, with_texts: bool) -> Result<String, String> {
    let packages = shipped(root)?;
    let (groups, without) = groups(&packages)?;
    let mut out = String::new();
    let _ = write!(
        out,
        "# Third-party notices\n\nGenerated by `cargo xtask gen-third-party-notices`; do not edit by hand.\n\n\
         Iqleb is released under the MIT licence (see `LICENSE`). It includes the {} third-party Rust \
         packages below: the normal dependencies of `iqleb`, `iqleb-cli` and `iqleb-shell-ext` in the \
         locked graph, for {}. The text of each licence is given once, followed by the packages that use \
         it and their copyright lines.\n\n",
        packages.len(),
        TARGETS.join(", ")
    );
    out.push_str(read_text(&root.join(BUNDLED_PROSE))?.trim());
    out.push_str("\n\n");
    mpl_section(&mut out, &packages);
    out.push_str("## Rust package licences\n\n");
    licence_sections(&mut out, "Licence text", &groups);
    if !without.is_empty() {
        out.push_str("## Packages that ship no licence file\n\n");
        out.push_str("Each package declares the licence below in its manifest. Its own text is not in the package and cannot be read offline; where the standard text of that licence is reproduced above it applies; otherwise it is available from the repository.\n\n");
        for p in &without {
            package_line(&mut out, p);
        }
        out.push('\n');
    }
    out.push_str("## NOTICE files\n\nThe NOTICE files shipped by the packages above, as Apache-2.0 section 4(d) requires.\n\n");
    for p in &packages {
        for (name, text) in texts(p)?.notices {
            let _ = writeln!(out, "### `{}` {} ({name})\n", p.name, p.version);
            block(&mut out, &text);
        }
    }
    bundled_c(&mut out, &packages)?;
    frontend_section(&mut out, root, with_texts)?;
    assets(&mut out, root)?;
    out.push_str("## Iqleb\n\n");
    block(&mut out, &read_text(&root.join("LICENSE"))?);
    Ok(out)
}
