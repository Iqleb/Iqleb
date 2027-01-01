use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const USAGE: &str = "\
usage: cargo xtask sha256sums [--out <path>] [--dir <dir>] [<file>...]

  --out   File to write the checksum manifest to.
          Default: SHA256SUMS (in the current directory).
  --dir   Add every regular file directly inside <dir> (non-recursive). May
          be given more than once. The output file is never checksummed, even
          if it already sits in one of these directories.
  <file>  Explicit files to add, on top of anything from --dir.

At least one file (via --dir or positionally) is required. Names are stored
as base names, so every input must have a distinct file name.";

const CHUNK: usize = 64 * 1024;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut out = PathBuf::from("SHA256SUMS");
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();

    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--out" => out = value("--out")?,
            "--dir" => dirs.push(value("--dir")?),
            other if other.starts_with("--") => {
                return Err(format!("unknown flag '{other}'\n{USAGE}"));
            }
            other => files.push(PathBuf::from(other)),
        }
    }

    let out_canon = out.canonicalize().ok();
    for dir in &dirs {
        for entry in std::fs::read_dir(dir)
            .map_err(|e| format!("reading directory {}: {e}", dir.display()))?
        {
            let entry = entry.map_err(|e| format!("reading directory {}: {e}", dir.display()))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if out_canon.is_some() && path.canonicalize().ok() == out_canon {
                continue;
            }
            files.push(path);
        }
    }

    let manifest = sha256sums(&files)?;

    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("creating {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(&out, &manifest).map_err(|e| format!("writing {}: {e}", out.display()))?;

    let count = manifest.lines().count();
    println!("Wrote {count} checksum(s) to {}", out.display());
    print!("{manifest}");
    Ok(())
}

fn sha256sums(files: &[PathBuf]) -> Result<String, String> {
    if files.is_empty() {
        return Err(format!("no files to checksum\n{USAGE}"));
    }

    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    for path in files {
        let name = path
            .file_name()
            .ok_or_else(|| format!("{} has no file name", path.display()))?
            .to_str()
            .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?
            .to_string();
        let digest = hash_file(path)?;
        if by_name.insert(name.clone(), digest).is_some() {
            return Err(format!(
                "two inputs share the file name '{name}' — checksum manifests key on the base name, so names must be unique"
            ));
        }
    }

    let mut manifest = String::new();
    for (name, digest) in &by_name {
        manifest.push_str(digest);
        manifest.push_str("  ");
        manifest.push_str(name);
        manifest.push('\n');
    }
    Ok(manifest)
}

pub(crate) fn hash_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("opening {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn hashes_match_the_known_sha256_vectors() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = write(tmp.path(), "empty", b"");
        let abc = write(tmp.path(), "abc", b"abc");
        assert_eq!(
            hash_file(&empty).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hash_file(&abc).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn manifest_is_sorted_and_uses_two_space_coreutils_format() {
        let tmp = tempfile::tempdir().unwrap();
        let z = write(tmp.path(), "zebra.bin", b"z");
        let a = write(tmp.path(), "alpha.bin", b"a");
        let manifest = sha256sums(&[z, a]).unwrap();

        let lines: Vec<&str> = manifest.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("  alpha.bin"), "{}", lines[0]);
        assert!(lines[1].ends_with("  zebra.bin"), "{}", lines[1]);
        assert_eq!(&lines[0][64..66], "  ");
        assert_eq!(lines[0].len(), 64 + 2 + "alpha.bin".len());
        assert!(manifest.ends_with('\n'));
    }

    #[test]
    fn stores_base_names_not_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("deep").join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let f = write(&nested, "artifact.zip", b"payload");
        let manifest = sha256sums(&[f]).unwrap();
        assert!(manifest.trim_end().ends_with("  artifact.zip"));
        assert!(!manifest.contains("deep"), "path leaked into manifest");
    }

    #[test]
    fn duplicate_base_names_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let a = write(tmp.path(), "a", b"1");
        let dup_dir = tmp.path().join("other");
        std::fs::create_dir_all(&dup_dir).unwrap();
        let b = write(&dup_dir, "a", b"2");
        let err = sha256sums(&[a, b]).unwrap_err();
        assert!(err.contains("share the file name 'a'"), "{err}");
    }

    #[test]
    fn empty_input_is_an_error() {
        assert!(sha256sums(&[]).unwrap_err().contains("no files"));
    }

    #[test]
    fn run_over_a_dir_writes_manifest_and_skips_the_output_file() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "one.exe", b"one");
        write(tmp.path(), "two.dll", b"two");
        let out = tmp.path().join("SHA256SUMS");

        run(&[
            "--dir".to_string(),
            tmp.path().to_str().unwrap().to_string(),
            "--out".to_string(),
            out.to_str().unwrap().to_string(),
        ])
        .unwrap();

        let manifest = std::fs::read_to_string(&out).unwrap();
        let names: Vec<&str> = manifest.lines().map(|l| &l[66..]).collect();
        assert_eq!(names, vec!["one.exe", "two.dll"]);
        assert!(!manifest.contains("SHA256SUMS"), "{manifest}");
    }

    #[test]
    fn run_rejects_unknown_flags_and_dangling_values() {
        assert!(run(&["--bogus".to_string()])
            .unwrap_err()
            .contains("--bogus"));
        assert!(run(&["--out".to_string()])
            .unwrap_err()
            .contains("--out needs a value"));
    }

    #[test]
    fn run_can_rerun_over_the_same_dir_idempotently() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "app.exe", b"app");
        let out = tmp.path().join("SHA256SUMS");
        let dir = tmp.path().to_str().unwrap().to_string();
        let args = [
            "--dir".to_string(),
            dir.clone(),
            "--out".to_string(),
            out.to_str().unwrap().to_string(),
        ];
        run(&args).unwrap();
        let first = std::fs::read_to_string(&out).unwrap();
        run(&args).unwrap();
        let second = std::fs::read_to_string(&out).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.lines().count(), 1);
    }
}
