#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::common::{iqleb, stderr_of, write_file};

struct FullTemp(PathBuf);

impl FullTemp {
    fn mount(path: &Path) -> Option<Self> {
        std::fs::create_dir(path).unwrap();
        let mounted = Command::new("mount")
            .args(["-t", "tmpfs", "-o", "size=200k", "tmpfs"])
            .arg(path)
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !mounted {
            return None;
        }
        let disk = FullTemp(path.to_path_buf());
        let mut filler = std::fs::File::create(path.join("fill")).unwrap();
        let _ = std::io::copy(&mut std::io::repeat(0), &mut filler);
        Some(disk)
    }
}

impl Drop for FullTemp {
    fn drop(&mut self) {
        let _ = Command::new("umount")
            .arg(&self.0)
            .stdin(Stdio::null())
            .status();
    }
}

#[test]
fn a_full_temporary_folder_fails_docx_naming_the_folder_and_tmpdir() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.md", "# Hi\n\ntext\n");
    let Some(disk) = FullTemp::mount(&dir.path().join("mnt")) else {
        return;
    };
    let output = iqleb()
        .current_dir(dir.path())
        .env("TMPDIR", &disk.0)
        .args(["convert", "a.md", "-o", "z.docx"])
        .output()
        .unwrap();
    let stderr = stderr_of(&output);
    assert!(!stderr.contains("ZipWriter"), "{stderr}");
    let temp = disk.0.display();
    assert_eq!(
        stderr,
        format!(
            "Failed while writing '{temp}': couldn't write the staged DOCX package in the temporary directory {temp}: No space left on device (os error 28). Free space there, make it writable, or point TMPDIR (TMP on Windows) at another folder, then try again.\n"
        )
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!dir.path().join("z.docx").exists());
    assert_eq!(std::fs::read_dir(&disk.0).unwrap().count(), 1);
}
