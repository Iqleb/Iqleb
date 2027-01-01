use std::path::{Path, PathBuf};

use sysinfo::Disks;

struct Volume {
    mount_point: PathBuf,
    total: u64,
    available: u64,
}

pub fn available_space(directory: &Path) -> Option<u64> {
    let volumes: Vec<_> = Disks::new_with_refreshed_list()
        .iter()
        .map(|disk| Volume {
            mount_point: disk.mount_point().to_path_buf(),
            total: disk.total_space(),
            available: disk.available_space(),
        })
        .collect();
    space_on(&volumes, directory)
}

fn space_on(volumes: &[Volume], directory: &Path) -> Option<u64> {
    let resolved = directory.canonicalize().ok()?;
    let resolved = resolved
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .map_or_else(|| resolved.clone(), PathBuf::from);
    volumes
        .iter()
        .filter(|volume| volume.total > 0 && holds(&volume.mount_point, &resolved))
        .max_by_key(|volume| {
            if resolved.starts_with(&volume.mount_point) {
                (volume.mount_point.as_os_str().len(), 0)
            } else {
                (0, volume.available)
            }
        })
        .map(|volume| volume.available)
}

#[cfg(unix)]
fn holds(mount_point: &Path, directory: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let device = |path: &Path| path.metadata().map(|metadata| metadata.dev()).ok();
    device(directory).is_some_and(|wanted| device(mount_point) == Some(wanted))
}

#[cfg(not(unix))]
fn holds(mount_point: &Path, directory: &Path) -> bool {
    directory.starts_with(mount_point)
}

#[cfg(test)]
mod tests;
