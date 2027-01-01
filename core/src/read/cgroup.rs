use std::fs;
use std::path::{Path, PathBuf};

const CGROUP_ROOT: &str = "/sys/fs/cgroup";
const PROC_SELF_CGROUP: &str = "/proc/self/cgroup";
const UNLIMITED_FLOOR: u64 = i64::MAX as u64 - 4095;

struct Hierarchy {
    limit_file: &'static str,
    resident_key: &'static str,
}

const V2: Hierarchy = Hierarchy {
    limit_file: "memory.max",
    resident_key: "anon",
};

const V1: Hierarchy = Hierarchy {
    limit_file: "memory.limit_in_bytes",
    resident_key: "total_rss",
};

pub(super) fn own_available_memory() -> Option<u64> {
    let proc_cgroup = fs::read_to_string(PROC_SELF_CGROUP).ok()?;
    available_memory(Path::new(CGROUP_ROOT), &proc_cgroup)
}

fn available_memory(cgroup_root: &Path, proc_cgroup: &str) -> Option<u64> {
    let (hierarchy, mount, process_path) = locate(cgroup_root, proc_cgroup)?;
    if process_path.split('/').any(|component| component == "..") {
        return None;
    }
    let mut dir = mount;
    let mut available = level_available(&dir, hierarchy);
    for component in process_path
        .split('/')
        .filter(|component| !component.is_empty() && *component != ".")
    {
        dir.push(component);
        available = available
            .into_iter()
            .chain(level_available(&dir, hierarchy))
            .min();
    }
    available
}

fn locate<'a>(
    cgroup_root: &Path,
    proc_cgroup: &'a str,
) -> Option<(&'static Hierarchy, PathBuf, &'a str)> {
    let mut unified = None;
    for line in proc_cgroup.lines() {
        let mut fields = line.splitn(3, ':');
        let (Some(_), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if controllers
            .split(',')
            .any(|controller| controller == "memory")
        {
            return Some((&V1, cgroup_root.join("memory"), path));
        }
        if controllers.is_empty() {
            unified = Some(path);
        }
    }
    unified.map(|path| (&V2, cgroup_root.to_path_buf(), path))
}

fn level_available(dir: &Path, hierarchy: &Hierarchy) -> Option<u64> {
    let limit = fs::read_to_string(dir.join(hierarchy.limit_file))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|limit| *limit < UNLIMITED_FLOOR)?;
    let stat = fs::read_to_string(dir.join("memory.stat")).ok()?;
    let resident = stat.lines().find_map(|line| {
        let (key, value) = line.split_once(' ')?;
        (key == hierarchy.resident_key)
            .then(|| value.trim().parse::<u64>().ok())
            .flatten()
    })?;
    Some(limit.saturating_sub(resident))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const GIB: u64 = 1024 * 1024 * 1024;
    const V1_UNLIMITED: &str = "9223372036854771712";

    fn level(root: &TempDir, relative: &str, limit_file: &str, limit: &str, stat: &str) {
        let dir = root.path().join(relative);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(limit_file), format!("{limit}\n")).unwrap();
        fs::write(dir.join("memory.stat"), stat).unwrap();
    }

    fn v2_level(root: &TempDir, relative: &str, limit: &str, anon: u64) {
        level(
            root,
            relative,
            "memory.max",
            limit,
            &format!("anon {anon}\nfile 4096\nkernel 8192\n"),
        );
    }

    fn v1_level(root: &TempDir, relative: &str, limit: &str, total_rss: u64) {
        level(
            root,
            relative,
            "memory.limit_in_bytes",
            limit,
            &format!("cache 4096\nrss 1\ntotal_cache 4096\ntotal_rss {total_rss}\n"),
        );
    }

    #[test]
    fn v2_leaf_limit_caps_the_budget() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "", "max", 0);
        v2_level(
            &root,
            "system.slice/iqleb.service",
            &GIB.to_string(),
            GIB / 4,
        );
        assert_eq!(
            available_memory(root.path(), "0::/system.slice/iqleb.service\n"),
            Some(GIB - GIB / 4)
        );
    }

    #[test]
    fn v2_tighter_ancestor_wins_over_the_leaf() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "a", &(2 * GIB).to_string(), GIB);
        v2_level(&root, "a/b", &(8 * GIB).to_string(), GIB / 2);
        v2_level(&root, "a/b/c", "max", GIB / 2);
        assert_eq!(available_memory(root.path(), "0::/a/b/c\n"), Some(GIB));
    }

    #[test]
    fn v2_tighter_leaf_wins_over_the_ancestor() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "a", &(8 * GIB).to_string(), GIB);
        v2_level(&root, "a/b", &GIB.to_string(), GIB / 2);
        assert_eq!(available_memory(root.path(), "0::/a/b\n"), Some(GIB / 2));
    }

    #[test]
    fn v1_nested_limit_caps_the_budget() {
        let root = TempDir::new().unwrap();
        v1_level(&root, "memory", V1_UNLIMITED, 5 * GIB);
        v1_level(
            &root,
            "memory/process_api/id/claude-code-bash",
            "14345912320",
            391_745_536,
        );
        assert_eq!(
            available_memory(
                root.path(),
                "4:memory:/process_api/id/claude-code-bash\n1:name=systemd:/\n"
            ),
            Some(14_345_912_320 - 391_745_536)
        );
    }

    #[test]
    fn hybrid_layout_reads_the_v1_memory_controller() {
        let root = TempDir::new().unwrap();
        v1_level(&root, "memory/user", &GIB.to_string(), GIB / 8);
        v2_level(&root, "unified/user", &(64 * GIB).to_string(), 0);
        assert_eq!(
            available_memory(
                root.path(),
                "12:cpu,cpuacct:/user\n7:memory:/user\n0::/user\n"
            ),
            Some(GIB - GIB / 8)
        );
    }

    #[test]
    fn unlimited_levels_impose_no_cap() {
        let v2 = TempDir::new().unwrap();
        v2_level(&v2, "a", "max", GIB);
        v2_level(&v2, "a/b", "max", GIB);
        assert_eq!(available_memory(v2.path(), "0::/a/b\n"), None);

        let v1 = TempDir::new().unwrap();
        v1_level(&v1, "memory", V1_UNLIMITED, GIB);
        v1_level(&v1, "memory/a", "9223372036854775807", GIB);
        assert_eq!(available_memory(v1.path(), "3:memory:/a\n"), None);
    }

    #[test]
    fn resident_above_the_limit_leaves_nothing() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "a", &GIB.to_string(), 2 * GIB);
        assert_eq!(available_memory(root.path(), "0::/a\n"), Some(0));
    }

    #[test]
    fn missing_or_unreadable_files_fail_open() {
        let root = TempDir::new().unwrap();
        assert_eq!(available_memory(root.path(), "0::/a/b\n"), None);
        assert_eq!(available_memory(root.path(), "7:memory:/a\n"), None);

        let limit_only = TempDir::new().unwrap();
        fs::create_dir_all(limit_only.path().join("a")).unwrap();
        fs::write(limit_only.path().join("a/memory.max"), "1048576\n").unwrap();
        assert_eq!(available_memory(limit_only.path(), "0::/a\n"), None);

        let garbage = TempDir::new().unwrap();
        v2_level(&garbage, "a", "not-a-number", 0);
        assert_eq!(available_memory(garbage.path(), "0::/a\n"), None);

        assert_eq!(available_memory(root.path(), ""), None);
        assert_eq!(available_memory(root.path(), "garbage\n"), None);
        assert_eq!(
            available_memory(&root.path().join("absent"), "0::/a\n"),
            None
        );
    }

    #[test]
    fn cgroup_namespace_root_reads_the_mount_root() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "", &GIB.to_string(), GIB / 2);
        assert_eq!(available_memory(root.path(), "0::/\n"), Some(GIB / 2));
    }

    #[test]
    fn paths_escaping_the_namespace_are_not_resolved() {
        let root = TempDir::new().unwrap();
        v2_level(&root, "", &GIB.to_string(), 0);
        assert_eq!(available_memory(root.path(), "0::/../sibling\n"), None);
    }

    #[test]
    fn the_running_process_resolves_without_panicking() {
        let _ = own_available_memory();
    }
}
