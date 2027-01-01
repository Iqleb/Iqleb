use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) static GUARDED_DISABLED: AtomicBool = AtomicBool::new(false);
pub(crate) static PAGES_GUARDED_DISABLED: AtomicBool = AtomicBool::new(false);
pub(crate) static FOOTER_WALK_DISABLED: AtomicBool = AtomicBool::new(false);
pub(crate) static PAGE_HEADERS_DISABLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn guarded_disabled() -> bool {
    GUARDED_DISABLED.load(Ordering::Relaxed)
}

pub(crate) fn pages_guarded_disabled() -> bool {
    PAGES_GUARDED_DISABLED.load(Ordering::Relaxed)
}

pub(crate) fn footer_walk_disabled() -> bool {
    FOOTER_WALK_DISABLED.load(Ordering::Relaxed)
}

pub(crate) fn page_headers_disabled() -> bool {
    PAGE_HEADERS_DISABLED.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;

    use crate::IqlebError;

    fn set_knockout(name: &str, enabled: bool) -> bool {
        match name {
            "guarded" => GUARDED_DISABLED.store(enabled, Ordering::Relaxed),
            "pages_guarded" => PAGES_GUARDED_DISABLED.store(enabled, Ordering::Relaxed),
            "footer_walk" => FOOTER_WALK_DISABLED.store(enabled, Ordering::Relaxed),
            "page_headers" => PAGE_HEADERS_DISABLED.store(enabled, Ordering::Relaxed),
            _ => return false,
        }
        true
    }

    struct GuardEntry {
        name: &'static str,
        boundary: &'static str,
        pins: &'static str,
        knockout: &'static str,
    }

    const GUARD_MANIFEST: &[GuardEntry] = &[
        GuardEntry {
            name: "guarded()",
            boundary:
                "footer Thrift decode inside ArrowReaderMetadata::load — the pre-reader phase",
            pins: "corpus seed `column_chunk_negative_offset`",
            knockout: "guarded",
        },
        GuardEntry {
            name: "PanicGuardedPages",
            boundary: "row-group page iteration",
            pins: "corpus seed `page_levels_bit_overrun_second_page`",
            knockout: "pages_guarded",
        },
        GuardEntry {
            name: "check_footer_metadata",
            boundary: "whole footer, before ArrowReaderMetadata::load",
            pins: "people.parquet fixture + huge/wrapping count footers",
            knockout: "footer_walk",
        },
        GuardEntry {
            name: "check_page_headers",
            boundary: "per-column-chunk page region, before page decode",
            pins: "corpus seed `page_uncompressed_size_overrun`",
            knockout: "page_headers",
        },
    ];

    #[test]
    fn every_manifest_entry_has_a_live_knockout_seam() {
        for entry in GUARD_MANIFEST {
            assert!(
                !entry.boundary.is_empty() && !entry.pins.is_empty(),
                "manifest entry '{}' must document both a boundary and what pins it",
                entry.name
            );
            assert!(
                set_knockout(entry.knockout, false),
                "manifest entry '{}' names knockout '{}' which has no seam — \
                 the guard was deleted without updating the manifest",
                entry.name,
                entry.knockout
            );
            if let Some(start) = entry.pins.find("corpus seed `") {
                let name = entry.pins[start + "corpus seed `".len()..]
                    .split('`')
                    .next()
                    .unwrap_or("");
                let seed = format!(
                    "{}/fuzz/corpus/parquet_read/{name}",
                    env!("CARGO_MANIFEST_DIR")
                );
                assert!(
                    std::path::Path::new(&seed).exists(),
                    "manifest entry '{}' pins corpus seed '{name}' which does not exist",
                    entry.name
                );
            }
        }
        for name in ["guarded", "pages_guarded", "footer_walk", "page_headers"] {
            assert!(
                GUARD_MANIFEST.iter().any(|e| e.knockout == name),
                "knockout '{name}' has no manifest entry — add one or remove the seam"
            );
        }
    }

    fn write_seed(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("seed.parquet");
        std::fs::write(&path, bytes).expect("write seed");
        (dir, path)
    }

    fn corpus_seed(name: &str) -> Vec<u8> {
        let path = format!(
            "{}/fuzz/corpus/parquet_read/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read(&path).unwrap_or_else(|e| panic!("read corpus seed {name}: {e}"))
    }

    fn drain(path: &Path) -> Result<(), IqlebError> {
        let source = crate::read::parquet::open(path)?;
        for batch in source.batches {
            let _ = batch?;
        }
        Ok(())
    }

    fn run_knockout_child(seam: &str) {
        let exe = std::env::current_exe().expect("test binary path");
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let child_full = format!("{module}::knockout_child");
        let output = Command::new(exe)
            .arg("--exact")
            .arg(&child_full)
            .arg("--nocapture")
            .env("IQLEB_KNOCKOUT_CHILD", seam)
            .output()
            .expect("spawn knockout child");
        let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
        log.push_str(&String::from_utf8_lossy(&output.stderr));

        assert!(
            output.status.code() != Some(0),
            "knockout child '{seam}' exited 0 after running its seed with the guard \
             removed — the guard is not load-bearing:\n{log}"
        );
        assert!(
            log.contains(&format!("KNOCKOUT_START {seam}")),
            "knockout child '{seam}' died before reaching its seed:\n{log}"
        );
        assert!(
            !log.contains("KNOCKOUT_SURVIVED"),
            "knockout child '{seam}' survived its seed with the guard removed — \
             guard removal changed nothing:\n{log}"
        );
        assert!(
            !log.contains("KNOCKOUT_SEAM_FAILED"),
            "knockout child '{seam}' could not disable its guard (seam missing?):\n{log}"
        );
    }

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    fn wrapping_count_footer() -> Vec<u8> {
        let mut metadata = vec![0x29u8, 0xFC];
        metadata.extend(varint(4_494_967_296));
        metadata.push(0x00);
        let mut file = b"PAR1".to_vec();
        file.extend_from_slice(&metadata);
        file.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
        file.extend_from_slice(b"PAR1");
        file
    }

    fn huge_count_footer() -> Vec<u8> {
        let mut metadata = vec![0x29u8, 0x1C, 0x48, 0x01, b'r', 0x00, 0x29, 0xFC];
        metadata.extend(varint(2_000_000_000));
        metadata.push(0x00);
        let mut file = b"PAR1".to_vec();
        file.extend_from_slice(&metadata);
        file.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
        file.extend_from_slice(b"PAR1");
        file
    }

    #[test]
    fn the_huge_count_footer_is_rejected_by_the_walk() {
        let (_dir, path) = write_seed(&huge_count_footer());
        let err = drain(&path).expect_err("must be rejected");
        assert_eq!(err.kind(), "invalid-data");
    }

    #[test]
    fn the_wrapping_count_footer_is_rejected_by_the_walk() {
        let (_dir, path) = write_seed(&wrapping_count_footer());
        let err = drain(&path).expect_err("must be rejected");
        assert_eq!(err.kind(), "invalid-data");
    }

    #[test]
    fn the_negative_offset_footer_passes_the_walk() {
        let bytes = corpus_seed("column_chunk_negative_offset");
        let (_dir, path) = write_seed(&bytes);
        let mut file = std::fs::File::open(&path).unwrap();
        assert!(
            crate::read::parquet_guard::check_footer_metadata(&path, &mut file).is_ok(),
            "the negative-offset footer must pass the walk (it is the guarded() pin's walk half)"
        );
    }

    #[test]
    fn the_resync_double_footer_still_passes_the_walk() {
        let bytes = corpus_seed("metadata_walk_resync_double");
        let (_dir, path) = write_seed(&bytes);
        let mut file = std::fs::File::open(&path).unwrap();
        assert!(
            crate::read::parquet_guard::check_footer_metadata(&path, &mut file).is_ok(),
            "the resync-double footer must still pass the walk"
        );
    }

    #[test]
    fn knockout_child() {
        let Ok(seam) = std::env::var("IQLEB_KNOCKOUT_CHILD") else {
            return;
        };
        let seed = match seam.as_str() {
            "guarded" => corpus_seed("column_chunk_negative_offset"),
            "pages_guarded" => corpus_seed("page_levels_bit_overrun_second_page"),
            "page_headers" => corpus_seed("page_uncompressed_size_overrun"),
            _ => huge_count_footer(),
        };
        if !set_knockout(&seam, true) {
            eprintln!("KNOCKOUT_SEAM_FAILED {seam}");
            return;
        }
        eprintln!("KNOCKOUT_START {seam}");
        #[cfg(target_os = "linux")]
        if ["footer_walk", "page_headers"].contains(&seam.as_str())
            && !cap_address_space(512 * 1024 * 1024)
        {
            eprintln!("KNOCKOUT_SEAM_FAILED {seam} setrlimit");
            return;
        }
        let (_dir, path) = write_seed(&seed);
        match drain(&path) {
            Ok(()) => println!("KNOCKOUT_SURVIVED Ok"),
            Err(_) => println!("KNOCKOUT_SURVIVED error"),
        }
    }

    #[test]
    fn guarded_knockout() {
        run_knockout_child("guarded");
    }

    #[test]
    fn pages_guarded_knockout() {
        run_knockout_child("pages_guarded");
    }

    #[allow(unsafe_code)]
    #[cfg(target_os = "linux")]
    fn cap_address_space(bytes: u64) -> bool {
        #[repr(C)]
        struct Rlimit {
            cur: u64,
            max: u64,
        }
        extern "C" {
            fn setrlimit(resource: u32, rlim: *const Rlimit) -> i32;
        }
        const RLIMIT_AS: u32 = 9;
        let lim = Rlimit {
            cur: bytes,
            max: bytes,
        };
        (unsafe { setrlimit(RLIMIT_AS, &lim) }) == 0
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn footer_walk_knockout() {
        run_knockout_child("footer_walk");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn page_headers_knockout() {
        run_knockout_child("page_headers");
    }
}
