use std::path::{Path, PathBuf};

pub(crate) fn clean(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    if let Some(unknown) = args
        .iter()
        .find(|a| !matches!(a.as_str(), "--agent" | "--dry-run" | "--deep"))
    {
        return Err(format!("unknown clean argument '{unknown}'"));
    }
    let flag = |name: &str| args.iter().any(|a| a == name);
    if flag("--agent") {
        return clean_agent(&repo_root, flag("--dry-run"), flag("--deep"));
    }
    if flag("--dry-run") || flag("--deep") {
        return Err("--dry-run and --deep require --agent".to_string());
    }
    let targets = [
        repo_root.join("node_modules").join(".vite"),
        repo_root.join("dist"),
        repo_root.join("target").join("sparse-package"),
        repo_root.join("target").join("install-dir"),
        repo_root.join("target").join("shell-ext-dev"),
    ];

    let mut cleaned_count = 0;
    for target in &targets {
        if target.exists() {
            safe_remove_dir(target)?;
            println!("Removed: {}", target.display());
            cleaned_count += 1;
        }
    }

    let node_modules = repo_root.join("node_modules");
    if node_modules.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&node_modules) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("deps_temp") || name_str.starts_with(".deps_temp") {
                    let path = entry.path();
                    if safe_remove_dir(&path).is_ok() {
                        println!("Removed stale temp: {}", path.display());
                        cleaned_count += 1;
                    }
                }
            }
        }
    }

    println!("Clean completed. {cleaned_count} directory/directories removed.");
    Ok(())
}

pub(super) fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

pub(super) fn is_cargo_target(dir: &Path) -> bool {
    dir.join("CACHEDIR.TAG").is_file() || dir.join(".rustc_info.json").is_file()
}

pub(super) fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            Some(if meta.is_dir() {
                dir_size(&entry.path())
            } else {
                meta.len()
            })
        })
        .sum()
}

pub(super) fn incremental_dirs(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if !is_real_dir(&path) {
            continue;
        }
        if entry.file_name() == "incremental" {
            found.push(path);
        } else if depth < 2 {
            incremental_dirs(&path, depth + 1, found);
        }
    }
}

pub(super) fn free_space(path: &Path) -> String {
    crate::preflight::probe(path)
        .map(|free| format!("{} GiB free on {}", free.kib >> 20, free.mount))
        .unwrap_or_else(|| "free space unknown".to_string())
}

pub(super) fn refuse_broad_target_dir(repo_root: &Path, dir: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!(
            "refusing CARGO_TARGET_DIR symlink {}",
            dir.display()
        ));
    }
    let resolved = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let repo = std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let home = std::env::var_os("HOME").map(|h| std::fs::canonicalize(&h).unwrap_or(h.into()));
    if repo.starts_with(&resolved) || home.is_some_and(|h| h == resolved) {
        return Err(format!(
            "refusing CARGO_TARGET_DIR {}: it contains the repository or is a home directory",
            dir.display()
        ));
    }
    Ok(())
}

pub(super) fn clean_agent(repo_root: &Path, dry_run: bool, deep: bool) -> Result<(), String> {
    if deep && !repo_root.join(".git").is_file() {
        return Err(
            "--deep refuses to delete the target directory of the primary checkout; \
             run it from a linked worktree"
                .to_string(),
        );
    }
    let custom = std::env::var_os("CARGO_TARGET_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| repo_root.join(dir));
    if let Some(dir) = &custom {
        refuse_broad_target_dir(repo_root, dir)?;
    }
    let mut roots = vec![
        custom.clone().unwrap_or_else(|| repo_root.join("target")),
        repo_root.join("core").join("fuzz").join("target"),
        repo_root.join("src-tauri").join("target"),
    ];
    roots.retain(|root| is_real_dir(root));
    if let Some(dir) = custom.as_ref().filter(|dir| roots.contains(dir)) {
        if !is_cargo_target(dir) {
            return Err(format!("{} is not a cargo target directory", dir.display()));
        }
    }
    roots.retain(|root| {
        let marked = is_cargo_target(root);
        if !marked {
            println!("skipping {}: not a cargo target directory", root.display());
        }
        marked
    });
    let mount = roots
        .first()
        .and_then(|root| root.parent())
        .unwrap_or(repo_root)
        .to_path_buf();

    let mut victims = Vec::new();
    for root in &roots {
        if deep {
            victims.push(root.clone());
        } else {
            incremental_dirs(root, 0, &mut victims);
        }
    }

    let mut freed = 0;
    for victim in &victims {
        let size = dir_size(victim);
        freed += size;
        println!("{} {} MiB", victim.display(), size >> 20);
        if !dry_run {
            safe_remove_dir(victim)?;
        }
    }
    println!("freed {} MiB; {}", freed >> 20, free_space(&mount));
    Ok(())
}

pub(super) fn safe_remove_dir(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }

    for _ in 0..3 {
        set_writeable_recursive(path);
        match std::fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }

    set_writeable_recursive(path);
    std::fs::remove_dir_all(path).map_err(|e| format!("failed to remove {}: {e}", path.display()))
}

pub(super) fn set_writeable_recursive(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    make_owner_writeable(path, &meta);
    if meta.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                set_writeable_recursive(&entry.path());
            }
        }
    }
}

#[cfg(unix)]
pub(super) fn make_owner_writeable(path: &Path, meta: &std::fs::Metadata) {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let wanted = if meta.is_dir() { 0o700 } else { 0o200 };
    if mode & wanted != wanted {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | wanted));
    }
}

#[cfg(not(unix))]
pub(super) fn make_owner_writeable(path: &Path, meta: &std::fs::Metadata) {
    let mut permissions = meta.permissions();
    if permissions.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        let _ = std::fs::set_permissions(path, permissions);
    }
}
