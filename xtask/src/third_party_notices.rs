mod collect;
pub(crate) mod frontend;
mod graph;
mod render;

use std::path::{Path, PathBuf};

pub(crate) const OUTPUT: &str = "THIRD-PARTY-NOTICES.md";

const USAGE: &str = "\
usage: cargo xtask gen-third-party-notices [--check] [--root <dir>]

  --check  Compare THIRD-PARTY-NOTICES.md
           against what the locked dependency graph renders now, and fail on
           any difference, without writing anything.
  --root   Checkout to read and write. Default: the repository root.

Reads `cargo metadata --locked --offline` and `cargo tree --locked --offline`
for the shipped roots on five targets, the licence files of every crate in the
local cargo cache, the production packages of pnpm-lock.yaml in node_modules,
docs/legal/bundled-notices.md, core/fonts, public/licenses
and LICENSE. Needs `cargo fetch --locked` to have filled the cache and
`pnpm install --frozen-lockfile --offline` to have filled node_modules (writing
only; --check without node_modules compares everything outside the frontend
section and the frontend package set from pnpm-lock.yaml); never uses the
network.";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut check = false;
    let mut root = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--check" => check = true,
            "--root" => {
                root = Some(PathBuf::from(
                    iter.next()
                        .ok_or_else(|| format!("--root needs a value\n{USAGE}"))?,
                ))
            }
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    let root = match root {
        Some(root) => root,
        None => crate::repo_root()?,
    };
    if check {
        verify(&root)
    } else {
        write(&root, &render::document(&root, true)?)
    }
}

fn split_frontend(document: &str) -> (String, String) {
    let Some(start) = document.find(render::FRONTEND_HEADING) else {
        return (document.to_string(), String::new());
    };
    let rest = &document[start + render::FRONTEND_HEADING.len()..];
    let end = rest.find("\n## ").map_or(document.len(), |i| {
        start + render::FRONTEND_HEADING.len() + i + 1
    });
    let set = document[start..end]
        .lines()
        .find(|line| line.starts_with(render::PACKAGE_SET_PREFIX))
        .unwrap_or_default();
    (
        format!("{}{}", &document[..start], &document[end..]),
        set.to_string(),
    )
}

fn verify(root: &Path) -> Result<(), String> {
    let with_texts = root.join("node_modules/.pnpm").is_dir();
    let document = render::document(root, with_texts)?;
    let committed = std::fs::read_to_string(root.join(OUTPUT)).unwrap_or_default();
    let same = if with_texts {
        committed == document
    } else {
        split_frontend(&committed) == split_frontend(&document)
    };
    if !same {
        return Err(format!(
            "{OUTPUT} is stale; run `cargo xtask gen-third-party-notices` and commit the result"
        ));
    }
    Ok(())
}

fn write(root: &Path, document: &str) -> Result<(), String> {
    let path = root.join(OUTPUT);
    std::fs::write(&path, document).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote {OUTPUT}");
    Ok(())
}
