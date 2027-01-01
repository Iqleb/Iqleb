use super::*;
use std::io::Error;

#[test]
fn a_descriptor_exhaustion_is_worded_as_the_open_file_limit() {
    for code in if cfg!(windows) { &[4][..] } else { &[23, 24] } {
        let error = reservation_failure(Path::new("."), &Error::from_raw_os_error(*code));
        let text = error.to_string();
        assert_eq!(error.kind(), "write-failed", "{text}");
        assert!(text.contains("`ulimit -n`"), "{text}");
        assert!(text.contains("--jobs"), "{text}");
        assert!(!text.contains("Choose another output directory"), "{text}");
    }
}

#[test]
fn another_reservation_failure_keeps_the_directory_advice() {
    let error = reservation_failure(Path::new("."), &Error::from_raw_os_error(13));
    let text = error.to_string();
    assert_eq!(error.kind(), "write-failed", "{text}");
    assert!(text.contains("Choose another output directory"), "{text}");
    assert!(!text.contains("ulimit"), "{text}");
}

#[test]
fn ordinary_folders_keep_the_full_staging_name() {
    assert_eq!(
        staging_name(100, 0x1234, 7, 0xabc).as_deref(),
        Some(".1234-7-abc.iqleb-tmp")
    );
}

#[cfg(unix)]
#[test]
fn staging_names_fit_beside_folders_up_to_the_path_limit() {
    let limit = STAGING_PATH_LIMIT;
    assert_eq!(
        limit,
        if cfg!(any(target_os = "linux", target_os = "android")) {
            4095
        } else {
            1023
        }
    );
    for folder in limit - 35..=limit {
        let name = staging_name(folder, 0x7fff_ffff, 0x1234, 0x3b9a_c9ff);
        match name {
            Some(name) => {
                assert!(folder + 1 + name.len() < STAGING_PATH_LIMIT, "{folder}");
                assert!(
                    name.starts_with('.') && name.ends_with(".iqleb-tmp"),
                    "{name}"
                );
                assert_eq!(
                    name.trim_end_matches(".iqleb-tmp").matches('-').count(),
                    2,
                    "{name}"
                );
            }
            None => assert!(
                folder + 2 + ".1234-0-0.iqleb-tmp".len() > STAGING_PATH_LIMIT,
                "{folder}"
            ),
        }
    }
    assert!(staging_name(limit - 35, 0x7fff_ffff, 0x1234, 0x3b9a_c9ff)
        .unwrap()
        .contains("7fffffff"));
    assert!(!staging_name(limit - 25, 0x7fff_ffff, 0x1234, 0x3b9a_c9ff)
        .unwrap()
        .contains("7fffffff"));
    assert!(staging_name(limit, 1, 0, 0).is_none());
    assert!(staging_name(limit - 18, 1, 0, 0).is_some());
    assert!(staging_name(limit - 17, 1, 0, 0).is_none());
}
