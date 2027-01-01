use super::*;
use std::os::windows::fs::symlink_file;
use std::sync::atomic::AtomicUsize;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("iqleb-ts-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stream() -> Vec<u8> {
    let mut bytes = vec![0; 188 * 5];
    bytes.iter_mut().step_by(188).for_each(|byte| *byte = 0x47);
    bytes
}

#[test]
fn only_local_files_that_hold_a_stream_pass() {
    let folder = Folder::new("local");
    let real = folder.file("real.ts", &stream());
    assert!(is_stream(&real));
    let not_a_drive_letter = PathBuf::from(format!(r"\\?\{}", real.display()));
    assert!(not_a_drive_letter.is_file());
    assert!(!is_stream(&not_a_drive_letter));
    assert!(!is_stream(
        &folder.file("code.ts", b"export const a = 1;\n")
    ));
    assert!(!is_stream(&folder.file("empty.ts", b"")));
    assert!(!is_stream(&folder.0.join("missing.ts")));
    std::fs::create_dir(folder.0.join("folder.ts")).unwrap();
    assert!(!is_stream(&folder.0.join("folder.ts")));
    let link = folder.0.join("link.ts");
    if symlink_file(&real, &link).is_ok() {
        assert!(!is_stream(&link));
    }
}

#[test]
fn a_network_path_is_never_touched() {
    for path in [
        r"\\localhost\C$\a.ts",
        r"\\?\UNC\localhost\C$\a.ts",
        r"\\.\pipe\a.ts",
        "a.ts",
        "",
    ] {
        assert!(!on_local_drive(Path::new(path)), "{path}");
    }
}

#[test]
fn a_verdict_holds_only_for_the_selection_that_was_checked() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Folder::new("verdict");
    let real = folder.file("real.ts", &stream());
    let code = folder.file("code.ts", b"let a;");
    assert!(check(vec![real.clone()]));
    assert!(passed(std::slice::from_ref(&real)));
    assert!(!passed(std::slice::from_ref(&code)));
    assert!(!check(vec![real.clone(), code]));
    assert!(!passed(&[real]));
}

#[test]
fn more_than_eight_files_are_not_read() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Folder::new("many");
    let real = folder.file("real.ts", &stream());
    assert!(check(vec![real.clone(); MAX_FILES]));
    assert!(!check(vec![real; MAX_FILES + 1]));
}

#[test]
fn a_stalled_read_is_not_waited_for_and_no_second_one_starts() {
    static STALLED: Mutex<()> = Mutex::new(());
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    fn stall(_: &Path) -> bool {
        STARTED.fetch_add(1, Ordering::AcqRel);
        drop(STALLED.lock());
        true
    }
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let files = vec![PathBuf::from("a.ts")];
    let stalled = STALLED.lock().unwrap();
    assert!(!within(Duration::from_millis(50), files.clone(), stall));
    assert!(CHECKING.load(Ordering::Acquire));
    assert!(!within(Duration::from_secs(5), files, stall));
    drop(stalled);
    while CHECKING.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(STARTED.load(Ordering::Acquire), 1);
}

#[test]
fn a_redirected_parent_is_skipped() {
    let folder = Folder::new("redirect");
    let target = folder.0.join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("real.ts"), stream()).unwrap();
    let link = folder.0.join("link");
    if std::os::windows::fs::symlink_dir(target, &link).is_ok() {
        assert!(!is_stream(&link.join("real.ts")));
    }
}
