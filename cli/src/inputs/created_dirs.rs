use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

pub(crate) struct CreatedDirs;

static CREATED_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) fn remove_created_dirs() {
    remove_registered_dirs(&CREATED_DIRS);
}

pub(super) fn remove_registered_dirs(registry: &Mutex<Vec<PathBuf>>) {
    let mut created = registry.lock().unwrap_or_else(PoisonError::into_inner);
    for dir in std::mem::take(&mut *created).iter().rev() {
        let _ = std::fs::remove_dir(dir);
    }
}

pub(super) fn retry_not_found<T>(
    mut operation: impl FnMut() -> std::io::Result<T>,
    mut repair: impl FnMut(),
) -> std::io::Result<T> {
    let first = match operation() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => error,
        other => return other,
    };
    for _ in 1..3 {
        repair();
        match operation() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            other => return other,
        }
    }
    Err(first)
}

fn removal_pending(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied
        || cfg!(target_os = "macos") && error.kind() == std::io::ErrorKind::InvalidInput
}

pub(super) fn outlast_removal<T>(
    mut probe: impl FnMut() -> std::io::Result<T>,
    mut pause: impl FnMut(u64),
) -> std::io::Result<T> {
    let mut outcome = probe();
    for wait in [1, 4, 16, 64] {
        if !matches!(&outcome, Err(error) if removal_pending(error)) {
            return outcome;
        }
        pause(wait);
        outcome = probe();
    }
    outcome
}

fn sleep_ms(pause: u64) {
    std::thread::sleep(std::time::Duration::from_millis(pause));
}

pub(super) fn canonical_requested(path: &Path, requested: &Path) -> std::io::Result<PathBuf> {
    retry_not_found(
        || {
            outlast_removal(
                || {
                    let resolved = std::fs::canonicalize(path)?;
                    path.symlink_metadata()?;
                    Ok(resolved)
                },
                sleep_ms,
            )
        },
        || {
            if iqleb_core::recreatable(requested) && path.starts_with(requested) {
                let _ = create_tracked(path);
            }
        },
    )
}

pub(super) fn create_tracked(dir: &Path) -> std::io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let mut chain: Vec<&Path> = dir
        .ancestors()
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .collect();
    chain.reverse();
    let mut created = CREATED_DIRS.lock().unwrap_or_else(PoisonError::into_inner);
    for path in chain {
        if path.is_dir() {
            continue;
        }
        match outlast_removal(|| iqleb_core::create_dir_usable(path), sleep_ms) {
            Ok(()) => created.push(path.to_path_buf()),
            Err(_) if path.is_dir() => {}
            Err(error) => {
                if error.kind() == std::io::ErrorKind::NotFound {
                    recreate_parent(path, &mut created);
                }
                return Err(error);
            }
        }
    }
    Ok(())
}

pub(super) fn recreate_parent(path: &Path, created: &mut Vec<PathBuf>) {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        if iqleb_core::create_dir_usable(parent).is_ok() {
            created.push(parent.to_path_buf());
        }
    }
}

pub(crate) fn check_output_dir_is_folder(dir: &Path) -> Result<(), String> {
    let normal: PathBuf = dir.components().collect();
    if let Some(blocker) = normal
        .ancestors()
        .find(|ancestor| ancestor.symlink_metadata().is_ok())
        .filter(|ancestor| !ancestor.is_dir() && ancestor.symlink_metadata().is_ok())
    {
        let subject = if blocker == normal {
            format!("--output-dir '{}' exists", dir.display())
        } else {
            format!(
                "--output-dir '{}' goes through '{}', which exists",
                dir.display(),
                blocker.display()
            )
        };
        return Err(format!(
            "{subject} but is not a folder. Choose a folder, or a path that does not exist yet."
        ));
    }
    Ok(())
}

pub(crate) fn create_output_dir(dir: &Path) -> Result<(), String> {
    check_output_dir_is_folder(dir)?;
    iqleb_core::allow_recreate(dir);
    retry_not_found(|| create_tracked(dir), || {})
        .map_err(|error| format!("creating {}: {error}", dir.display()))
}

impl Drop for CreatedDirs {
    fn drop(&mut self) {
        remove_created_dirs();
    }
}

pub(super) fn existing_ancestor(parent: &Path, output_root: &Path) -> PathBuf {
    let scan = || {
        parent
            .ancestors()
            .find(|ancestor| outlast_removal(|| ancestor.symlink_metadata(), sleep_ms).is_ok())
            .unwrap_or(Path::new("."))
            .to_path_buf()
    };
    let mut existing = scan();
    for _ in 1..3 {
        if existing.starts_with(output_root) || !iqleb_core::recreatable(output_root) {
            break;
        }
        let _ = create_tracked(output_root);
        existing = scan();
    }
    existing
}

pub(crate) fn contained_output_dir(output: &Path, output_root: &Path) -> Result<(), String> {
    let parent = output.parent().unwrap_or(Path::new(""));
    let escapes = |detail: &str| {
        format!(
            "'{}' resolves outside --output-dir '{}' {detail}; nothing was written.",
            output.display(),
            output_root.display()
        )
    };
    let relative = parent.strip_prefix(output_root).unwrap_or(parent);
    if relative
        .components()
        .any(|part| part == Component::ParentDir)
    {
        return Err(escapes("through '..'"));
    }
    let root = canonical_requested(output_root, output_root)
        .map_err(|error| format!("{}: {error}", output_root.display()))?;
    let existing = existing_ancestor(parent, output_root);
    let resolved = canonical_requested(&existing, output_root)
        .map_err(|error| format!("{}: {error}", existing.display()))?;
    if !resolved.starts_with(&root) {
        return Err(escapes("through a link"));
    }
    create_output_dir(parent)
}
