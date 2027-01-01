#[cfg(windows)]
use super::replace_existing;
use super::{inspect_backup, move_noreplace, publish_attempt, reserve_backup, BackupState};
use std::io::ErrorKind;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

#[test]
fn move_noreplace_refuses_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("staged");
    let to = dir.path().join("destination");
    std::fs::write(&from, b"staged").unwrap();
    std::fs::write(&to, b"original").unwrap();
    let error = move_noreplace(&from, &to).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
    assert_eq!(std::fs::read(&from).unwrap(), b"staged");
}

#[test]
fn move_noreplace_publishes_absent_destination() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("staged");
    let to = dir.path().join("destination");
    std::fs::write(&from, b"staged").unwrap();
    move_noreplace(&from, &to).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"staged");
    assert!(!from.exists());
}

#[cfg(windows)]
#[test]
fn replace_existing_swaps_in_the_staged_file() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("staged");
    let to = dir.path().join("destination");
    std::fs::write(&from, b"staged").unwrap();
    std::fs::write(&to, b"original").unwrap();
    let (backup, _) = reserve_backup(&from).unwrap();
    replace_existing(&from, &to, &backup).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"staged");
    assert_eq!(std::fs::read(&backup).unwrap(), b"original");
    assert!(!from.exists());
}

#[cfg(windows)]
#[test]
fn replace_existing_refuses_an_absent_destination() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("staged");
    std::fs::write(&from, b"staged").unwrap();
    let (backup, placeholder_id) = reserve_backup(&from).unwrap();
    let error = replace_existing(&from, &dir.path().join("destination"), &backup).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(from.exists());
    assert_eq!(
        inspect_backup(&backup, placeholder_id),
        BackupState::UntouchedPlaceholder
    );
}

fn staged_over_original() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join(".1-2-3.iqleb-tmp");
    let to = dir.path().join("destination");
    std::fs::write(&from, b"staged").unwrap();
    std::fs::write(&to, b"original").unwrap();
    (dir, from, to)
}

#[test]
fn inspect_backup_classifies_missing_placeholder_and_different_file() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join(".1-2-3.iqleb-tmp");
    std::fs::write(&from, b"staged").unwrap();
    let (backup, placeholder_id) = reserve_backup(&from).unwrap();
    assert_eq!(
        inspect_backup(&backup, placeholder_id),
        BackupState::UntouchedPlaceholder
    );
    std::fs::write(&backup, b"x").unwrap();
    assert_eq!(
        inspect_backup(&backup, placeholder_id),
        BackupState::DifferentFile
    );
    let other = dir.path().join("other");
    std::fs::write(&other, b"").unwrap();
    assert_eq!(
        inspect_backup(&other, placeholder_id),
        BackupState::DifferentFile
    );
    std::fs::remove_file(&backup).unwrap();
    assert_eq!(
        inspect_backup(&backup, placeholder_id),
        BackupState::Missing
    );
}

#[test]
fn missing_backup_clears_displaced_without_calling_replace() {
    let (dir, _from, to) = staged_over_original();
    let missing = dir.path().join("missing-source");
    let gone = dir.path().join("gone.iqleb-old");
    let mut displaced = Some((gone, (1, 2)));
    let mut calls = 0usize;
    let error = publish_attempt(
        &missing,
        &to,
        &mut displaced,
        |_, _, _| {
            calls += 1;
            Ok(())
        },
        inspect_backup,
        |_| panic!("must not reserve while displaced exists"),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(calls, 0);
    assert!(displaced.is_none());
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
}

#[cfg(windows)]
#[test]
fn successful_replace_discards_owned_backup_and_preserves_unowned_neighbor() {
    use std::os::windows::fs::OpenOptionsExt;

    let (dir, from, to) = staged_over_original();
    let sentinel = dir.path().join(".1-2-3.iqleb-tmp.old");
    std::fs::write(&sentinel, b"sentinel").unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let mut displaced = None;
    let mut reserved = None;
    let mut replace_calls = 0usize;
    publish_attempt(
        &from,
        &to,
        &mut displaced,
        |src, dst, bak| {
            replace_calls += 1;
            drop(holder);
            replace_existing(src, dst, bak)
        },
        inspect_backup,
        |src| {
            let entry = reserve_backup(src)?;
            reserved = Some(entry.0.clone());
            Ok(entry)
        },
    )
    .unwrap();
    assert_eq!(replace_calls, 1);
    assert!(displaced.is_none());
    assert!(!reserved.unwrap().exists());
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"sentinel");
    assert_eq!(std::fs::read(&to).unwrap(), b"staged");
    assert!(!from.exists());
}

#[cfg(windows)]
#[test]
fn failed_replace_discards_untouched_placeholder_and_preserves_unowned_neighbor() {
    use std::os::windows::fs::OpenOptionsExt;

    let (dir, from, to) = staged_over_original();
    let sentinel = dir.path().join(".1-2-3.iqleb-tmp.old");
    std::fs::write(&sentinel, b"sentinel").unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let mut displaced = None;
    let mut reserved = None;
    let mut replace_calls = 0usize;
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |src, dst, bak| {
            replace_calls += 1;
            replace_existing(src, dst, bak)
        },
        inspect_backup,
        |src| {
            let entry = reserve_backup(src)?;
            reserved = Some(entry.0.clone());
            Ok(entry)
        },
    )
    .unwrap_err();
    drop(holder);
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(replace_calls, 1);
    assert!(displaced.is_none());
    assert!(!reserved.unwrap().exists());
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"sentinel");
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
    assert_eq!(std::fs::read(&from).unwrap(), b"staged");
}

#[cfg(windows)]
#[test]
fn displaced_old_file_is_restored_when_replace_fails() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_dir, from, to) = staged_over_original();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let mut displaced = None;
    let mut reserved = None;
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, dst, bak| {
            drop(holder);
            std::fs::rename(dst, bak).unwrap();
            Err(std::io::Error::from_raw_os_error(1177))
        },
        inspect_backup,
        |src| {
            let entry = reserve_backup(src)?;
            reserved = Some(entry.0.clone());
            Ok(entry)
        },
    )
    .unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
    assert!(displaced.is_none());
    assert!(!reserved.unwrap().exists());
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
    assert_eq!(std::fs::read(&from).unwrap(), b"staged");
}

#[cfg(windows)]
#[test]
fn an_old_file_that_cannot_be_put_back_stays_across_retries_and_is_not_replaced_twice() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_dir, from, to) = staged_over_original();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let mut displaced = None;
    let mut reserved = None;
    let mut replace_calls = 0usize;
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, dst, bak| {
            replace_calls += 1;
            drop(holder);
            std::fs::rename(dst, bak).unwrap();
            std::fs::write(dst, b"other").unwrap();
            Err(std::io::Error::from_raw_os_error(1177))
        },
        inspect_backup,
        |src| {
            let entry = reserve_backup(src)?;
            reserved = Some(entry.0.clone());
            Ok(entry)
        },
    )
    .unwrap_err();
    let backup = reserved.unwrap();
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(replace_calls, 1);
    assert_eq!(displaced.as_ref().map(|(path, _)| path), Some(&backup));
    assert_eq!(std::fs::read(&to).unwrap(), b"other");
    assert_eq!(std::fs::read(&backup).unwrap(), b"original");

    let second_holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, _, _| {
            replace_calls += 1;
            Ok(())
        },
        inspect_backup,
        |_| panic!("must not reserve while displaced exists"),
    )
    .unwrap_err();
    drop(second_holder);
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(replace_calls, 1);
    assert_eq!(displaced.as_ref().map(|(path, _)| path), Some(&backup));
    assert_eq!(std::fs::read(&backup).unwrap(), b"original");
}

#[cfg(windows)]
#[test]
fn displaced_old_file_is_discarded_when_a_later_rename_succeeds() {
    let (_dir, from, to) = staged_over_original();
    let (backup, placeholder_id) = reserve_backup(&from).unwrap();
    std::fs::write(&backup, b"old").unwrap();
    let mut displaced = Some((backup.clone(), placeholder_id));
    publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, _, _| panic!("must not call replace"),
        inspect_backup,
        |_| panic!("must not reserve"),
    )
    .unwrap();
    assert!(displaced.is_none());
    assert!(!backup.exists());
    assert_eq!(std::fs::read(&to).unwrap(), b"staged");
}

#[cfg(windows)]
#[test]
fn unreadable_backup_is_reinspected_and_discarded_when_untouched_placeholder() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_dir, from, to) = staged_over_original();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&to)
        .unwrap();
    let (backup, placeholder_id) = reserve_backup(&from).unwrap();
    let mut displaced = None;
    let mut calls = 0usize;
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, _, _| {
            calls += 1;
            Err(std::io::Error::from_raw_os_error(1175))
        },
        |_, _| BackupState::Unreadable,
        |_| Ok((backup.clone(), placeholder_id)),
    )
    .unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(calls, 1);
    assert_eq!(displaced.as_ref().map(|(path, _)| path), Some(&backup));
    assert!(backup.exists());
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, _, _| {
            calls += 1;
            Ok(())
        },
        inspect_backup,
        |_| panic!("must not reserve on reconcile retry"),
    )
    .unwrap_err();
    drop(holder);
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(calls, 1);
    assert!(displaced.is_none());
    assert!(!backup.exists());
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
}

#[cfg(windows)]
#[test]
fn read_only_destination_skips_replace_fallback() {
    let (_dir, from, to) = staged_over_original();
    let original_perms = std::fs::metadata(&to).unwrap().permissions();
    let mut perms = original_perms.clone();
    perms.set_readonly(true);
    std::fs::set_permissions(&to, perms).unwrap();
    let mut displaced = None;
    let mut replace_calls = 0usize;
    let error = publish_attempt(
        &from,
        &to,
        &mut displaced,
        |_, _, _| {
            replace_calls += 1;
            Ok(())
        },
        inspect_backup,
        |_| panic!("must not reserve for read-only destination"),
    )
    .unwrap_err();
    let _ = std::fs::set_permissions(&to, original_perms);
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(replace_calls, 0);
    assert_eq!(std::fs::read(&to).unwrap(), b"original");
}

#[cfg(windows)]
#[test]
fn bare_relative_staging_name_reserves_backup_in_current_directory() {
    struct RemoveOnDrop(PathBuf);
    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    let (backup, placeholder_id) = reserve_backup(Path::new("stage")).unwrap();
    let guard = RemoveOnDrop(backup.clone());
    let name = backup.file_name().unwrap().to_string_lossy().into_owned();
    let state = inspect_backup(&backup, placeholder_id);
    assert_eq!(backup.parent(), Some(Path::new("")));
    assert!(name.starts_with('.') && name.ends_with(".iqleb-old"));
    assert_eq!(state, BackupState::UntouchedPlaceholder);
    drop(guard);
    assert!(!backup.exists());
}

#[test]
fn a_publish_over_an_existing_file_leaves_no_kept_copy() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("destination");
    std::fs::write(&to, b"original").unwrap();
    let claim = super::ClaimedFile::create(&dir.path().join(".1-2-3.iqleb-tmp")).unwrap();
    std::fs::write(claim.path(), b"staged").unwrap();
    claim.rename(&to).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"staged");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn successful_publish_does_not_remove_an_unowned_neighbor() {
    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join("stage");
    let stage_old = dir.path().join("stage.old");
    let claim = super::ClaimedFile::create(&stage).unwrap();
    std::fs::write(claim.path(), b"published").unwrap();
    claim.rename(&stage_old).unwrap();
    assert_eq!(std::fs::read(&stage_old).unwrap(), b"published");

    for existing_output in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join("stage");
        let out = dir.path().join("out");
        let sentinel = dir.path().join("stage.old");
        std::fs::write(&sentinel, b"sentinel").unwrap();
        if existing_output {
            std::fs::write(&out, b"old").unwrap();
        }
        let claim = super::ClaimedFile::create(&stage).unwrap();
        std::fs::write(claim.path(), b"new").unwrap();
        claim.rename(&out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"sentinel");
    }
}

#[cfg(windows)]
#[test]
fn transient_share_lock_on_staging_file_publishes_once_released() {
    use std::os::windows::fs::OpenOptionsExt;

    for existing_output in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join("stage");
        let out = dir.path().join("out");
        if existing_output {
            std::fs::write(&out, b"old").unwrap();
        }
        let claim = super::ClaimedFile::create(&stage).unwrap();
        std::fs::write(claim.path(), b"new").unwrap();
        claim.unhold();
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1)
            .open(&stage)
            .unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let release = std::sync::Arc::clone(&barrier);
        let thread = std::thread::spawn(move || {
            release.wait();
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(holder);
        });
        barrier.wait();
        claim.rename(&out).unwrap();
        thread.join().unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[cfg(windows)]
#[test]
fn transient_share_lock_on_destination_publishes_once_released() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join("stage");
    let out = dir.path().join("out");
    std::fs::write(&out, b"old").unwrap();
    let claim = super::ClaimedFile::create(&stage).unwrap();
    std::fs::write(claim.path(), b"new").unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&out)
        .unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let release = std::sync::Arc::clone(&barrier);
    let thread = std::thread::spawn(move || {
        release.wait();
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(holder);
    });
    barrier.wait();
    claim.rename(&out).unwrap();
    thread.join().unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[test]
fn true_delete_pending_destination_publishes_once_handle_closes() {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *mut std::ffi::c_void,
            disp: u32,
            flags: u32,
            template: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn SetFileInformationByHandle(
            file: *mut std::ffi::c_void,
            class: i32,
            info: *const std::ffi::c_void,
            size: u32,
        ) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }

    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join("stage");
    let out = dir.path().join("out");
    std::fs::write(&out, b"old").unwrap();
    let claim = super::ClaimedFile::create(&stage).unwrap();
    std::fs::write(claim.path(), b"new").unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x7)
        .open(&out)
        .unwrap();
    let wide: Vec<u16> = out.as_os_str().encode_wide().chain([0]).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0x8001_0000,
            0x7,
            std::ptr::null_mut(),
            3,
            0x80,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(handle, -1isize as *mut std::ffi::c_void);
    let delete_flag: u8 = 1;
    let marked = unsafe {
        SetFileInformationByHandle(handle, 4, std::ptr::from_ref(&delete_flag).cast(), 1)
    };
    unsafe { CloseHandle(handle) };
    assert_ne!(marked, 0);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let release = std::sync::Arc::clone(&barrier);
    let thread = std::thread::spawn(move || {
        release.wait();
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(holder);
    });
    barrier.wait();
    claim.rename(&out).unwrap();
    thread.join().unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[test]
fn mapped_destination_with_share_delete_publishes_cleanly_without_leftover_backup() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileMappingW(
            file: *mut std::ffi::c_void,
            attrs: *mut std::ffi::c_void,
            protect: u32,
            max_high: u32,
            max_low: u32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn MapViewOfFile(
            mapping: *mut std::ffi::c_void,
            access: u32,
            offset_high: u32,
            offset_low: u32,
            bytes: usize,
        ) -> *mut std::ffi::c_void;
        fn UnmapViewOfFile(base: *const std::ffi::c_void) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }

    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join("stage");
    let out = dir.path().join("out");
    std::fs::write(&out, b"old").unwrap();
    let claim = super::ClaimedFile::create(&stage).unwrap();
    std::fs::write(claim.path(), b"new").unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x7)
        .open(&out)
        .unwrap();
    let mapping = unsafe {
        CreateFileMappingW(
            holder.as_raw_handle(),
            std::ptr::null_mut(),
            0x02,
            0,
            0,
            std::ptr::null(),
        )
    };
    assert!(!mapping.is_null());
    let view = unsafe { MapViewOfFile(mapping, 0x0004, 0, 0, 0) };
    assert!(!view.is_null());
    let outcome = claim.rename(&out);
    unsafe {
        UnmapViewOfFile(view);
        CloseHandle(mapping);
    }
    drop(holder);
    outcome.unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn permanently_locked_destination_fails_and_leaves_no_backup() {
    use std::os::windows::fs::OpenOptionsExt;

    for share in [0x0u32, 0x1] {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join("stage");
        let out = dir.path().join("out");
        std::fs::write(&out, b"old").unwrap();
        let claim = super::ClaimedFile::create(&stage).unwrap();
        std::fs::write(claim.path(), b"new").unwrap();
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(&out)
            .unwrap();
        let error = claim.rename(&out).unwrap_err();
        drop(holder);
        assert_eq!(error.raw_os_error(), Some(5));
        assert_eq!(std::fs::read(&out).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
