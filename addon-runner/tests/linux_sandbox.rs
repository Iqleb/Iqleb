use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iqleb_addon_runner::{Failure, Finished, SystemSandbox};

use crate::common::{after, greeted, Fake};
use crate::program_broker::{run, INVALID};

fn kernel_is_old() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap();
    let mut numbers = release
        .split(['.', '-'])
        .map(|part| part.parse().unwrap_or(0));
    let version: (u32, u32) = (numbers.next().unwrap(), numbers.next().unwrap());
    version < (6, 2)
}

fn on_this_kernel(wanted: &str) -> &str {
    if kernel_is_old() {
        "sandbox-unavailable"
    } else {
        wanted
    }
}

fn code(fake: &Fake) -> &'static str {
    let result = match fake.run_in(&SystemSandbox, &|| false).0 {
        Ok(Finished::Converted(_)) => "done",
        Ok(Finished::Inspected { .. }) => "inspected",
        Err(failure) => failure.code(),
    };
    assert_eq!(fake.left_behind(), 0);
    result
}

fn expect(script: &str, wanted: &str) {
    let wanted = on_this_kernel(wanted);
    assert_eq!(code(&Fake::new(script)), wanted, "{script}");
}

fn said(fake: &Fake) -> String {
    match fake.run_in(&SystemSandbox, &|| false).0 {
        Err(Failure::Addon { errors, .. }) => errors,
        Err(failure) if kernel_is_old() => {
            assert_eq!(failure.code(), "sandbox-unavailable");
            String::new()
        }
        Err(failure) => panic!("{failure:?}"),
        Ok(_) => panic!("it finished"),
    }
}

fn number(text: &str, name: &str) -> u64 {
    let line = text.lines().find_map(|line| line.strip_prefix(name));
    line.unwrap_or_else(|| panic!("{text}"))
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn nothing_gets_out_of_the_sandbox() {
    let mut fake = Fake::new("");
    let input = fake.home.path().join("in.heic");
    let script = greeted(&format!("probe {}\n{INVALID}", input.display()));
    std::fs::write(fake.enabled.folder.join("script"), script).unwrap();
    std::fs::write(fake.enabled.folder.join("unlisted"), "private").unwrap();
    fake.limits.memory = 200 << 20;
    let before = std::fs::metadata(&input).unwrap();
    let text = said(&fake);
    if kernel_is_old() {
        return;
    }
    assert!(!text.contains("FAIL"), "{text}");
    assert_eq!(number(&text, "checks:"), 85, "{text}");
    let after = std::fs::metadata(&input).unwrap();
    assert_eq!(before.permissions(), after.permissions());
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    assert_eq!(std::fs::read(&input).unwrap(), b"input");
}

#[test]
fn every_kind_of_misbehaviour_ends_the_same_way_in_the_sandbox() {
    let done = "write out.png 10\nsay 1 {\"type\":\"done\"}";
    for (steps, wanted) in [
        (done, "done"),
        (INVALID, "invalid-data"),
        ("abort", "addon-crashed"),
        ("exit 0", "addon-crashed"),
        ("raise 24", "addon-timeout"),
        ("write out.png 2000000", "addon-output-rejected"),
        ("files 65\nhang", "addon-output-rejected"),
        ("folder hidden", "addon-crashed"),
        ("say 1 nonsense", "addon-protocol"),
        (&format!("{done}\nexit 3"), "addon-crashed"),
        (&format!("{done}\nhang"), "addon-timeout"),
        (&format!("{done}\nlock"), "addon-crashed"),
    ] {
        expect(&greeted(steps), wanted);
    }
}

#[test]
fn time_ends_an_addon_in_the_sandbox() {
    let mut fake = Fake::new(&greeted("hang"));
    fake.limits.stall = Duration::from_millis(300);
    assert_eq!(code(&fake), on_this_kernel("addon-timeout"));
}

#[test]
fn cancelling_ends_an_addon_in_the_sandbox() {
    if kernel_is_old() {
        return;
    }
    let fake = Fake::new(&greeted("hang"));
    let result = fake.run_in(&SystemSandbox, &after(15)).0;
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert_eq!(fake.left_behind(), 0);
}

#[test]
fn threads_and_memory_stop_at_their_limits() {
    if kernel_is_old() {
        return;
    }
    let text = said(&Fake::new(&greeted(&format!("threads 300\n{INVALID}"))));
    assert_eq!(number(&text, "threads:"), 128);
    let text = said(&Fake::new(&greeted(&format!(
        "threads-at-once 4\n{INVALID}"
    ))));
    let held = number(&text, "held:");
    assert!((20..=155).contains(&held), "{held}");
    let mut fake = Fake::new(&greeted(&format!("eat-memory\n{INVALID}")));
    fake.limits.memory = 100 << 20;
    let eaten = number(&said(&fake), "memory:");
    assert!((50..100).contains(&eaten), "{eaten}");
}

#[test]
fn many_open_files_of_iqleb_do_not_stop_an_addon() {
    let open: Vec<_> = (0..200)
        .map(|_| std::fs::File::open("/dev/null").unwrap())
        .collect();
    expect(&greeted(INVALID), "invalid-data");
    drop(open);
}

#[test]
fn a_program_that_is_not_for_this_system_never_starts() {
    let fake = Fake::new("");
    std::fs::remove_file(&fake.enabled.executable).unwrap();
    std::fs::write(
        &fake.enabled.executable,
        "#!/bin/sh\necho hello\n".repeat(9),
    )
    .unwrap();
    assert_eq!(code(&fake), on_this_kernel("addon-crashed"));
}

#[test]
fn another_way_into_the_kernel_ends_the_addon() {
    for way in ["old-entry", "x32-entry"] {
        let fake = Fake::new(&greeted(&format!("{way}\nhang")));
        let Err(Failure::Core { code, errors, .. }) = fake.run_in(&SystemSandbox, &|| false).0
        else {
            panic!();
        };
        let wanted = on_this_kernel("addon-crashed");
        assert_eq!((code, errors.as_str()), (wanted, ""), "{way}");
    }
}

fn process_of(executable: &Path) -> Option<PathBuf> {
    std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|process| {
            std::fs::read_link(process.join("exe")).is_ok_and(|found| found == executable)
        })
}

fn wait_for<T>(mut found: impl FnMut() -> Option<T>) -> T {
    for _ in 0..3000 {
        if let Some(found) = found() {
            return found;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never happened");
}

fn hanging(fake: &Fake) -> PathBuf {
    let executable = std::fs::canonicalize(&fake.enabled.executable).unwrap();
    wait_for(|| {
        let process = process_of(&executable)?;
        let ready = fake
            .work()
            .read_dir()
            .unwrap()
            .flatten()
            .any(|entry| entry.path().join("ready").exists());
        ready.then_some(process)
    })
}

#[test]
fn a_running_addon_has_no_rights_no_foreign_files_and_all_limits() {
    if kernel_is_old() {
        return;
    }
    let inherited = std::fs::File::open("/dev/null").unwrap();
    unsafe { libc::fcntl(inherited.as_raw_fd(), libc::F_SETFD, 0) };
    let fake = Fake::new(&greeted("write ready 1\nhang"));
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let process = hanging(&fake);
            let read = |name: &str| std::fs::read_to_string(process.join(name)).unwrap();
            let status = read("status");
            for line in [
                "CapInh:\t0",
                "CapPrm:\t0",
                "CapEff:\t0",
                "CapAmb:\t0",
                "NoNewPrivs:\t1",
                "Seccomp_filters:\t2",
            ] {
                let (name, wanted) = line.split_once('\t').unwrap();
                let found = status
                    .lines()
                    .find_map(|line| line.strip_prefix(name))
                    .unwrap();
                assert_eq!(
                    found.trim().trim_start_matches('0'),
                    wanted.trim_start_matches('0'),
                    "{line}"
                );
            }
            let limits = read("limits");
            let processors = std::thread::available_parallelism().unwrap().get();
            for (name, soft, hard) in [
                ("Max cpu time", 20 * processors, 20 * processors + 1),
                ("Max file size", 1 << 20, 1 << 20),
                ("Max core file size", 0, 0),
                ("Max open files", 64, 64),
                ("Max locked memory", 0, 0),
                ("Max address space", 1 << 30, 1 << 30),
            ] {
                let line = limits
                    .lines()
                    .find_map(|line| line.strip_prefix(name))
                    .unwrap();
                let found: Vec<_> = line.split_whitespace().take(2).collect();
                assert_eq!(found, [soft.to_string(), hard.to_string()], "{name}");
            }
            let stat = read("stat");
            let session = stat
                .rsplit(')')
                .next()
                .unwrap()
                .split_whitespace()
                .nth(3)
                .unwrap();
            assert_eq!(process.file_name().unwrap(), session);
            let mut open: Vec<_> = std::fs::read_dir(process.join("fd"))
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().into_string().unwrap())
                .collect();
            open.sort();
            assert_eq!(open, ["0", "1", "2", "3"]);
            done.store(true, Ordering::SeqCst);
        });
        let waited = after(750);
        let cancelled = || done.load(Ordering::SeqCst) || waited();
        assert_eq!(
            fake.run_in(&SystemSandbox, &cancelled).0.err(),
            Some(Failure::Cancelled)
        );
    });
    assert!(done.into_inner());
}

const HOME: &str = "IQLEB_TEST_LAUNCHER_HOME";

#[test]
#[ignore = "started by an_addon_dies_with_iqleb, which kills it"]
fn a_launcher_that_is_killed() {
    let fake = Fake::new(&greeted("write ready 1\nhang"));
    let place = std::env::var_os(HOME).unwrap();
    std::fs::write(place, fake.enabled.executable.to_str().unwrap()).unwrap();
    let _ = fake.run_in(&SystemSandbox, &|| false);
}

#[test]
fn an_addon_dies_with_iqleb() {
    if kernel_is_old() {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("place");
    let mut launcher = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "linux_sandbox::a_launcher_that_is_killed",
        ])
        .env(HOME, &place)
        .env("TMPDIR", folder.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let process = wait_for(|| {
        let executable = std::fs::read_to_string(&place).ok()?;
        process_of(&std::fs::canonicalize(executable).ok()?)
    });
    launcher.kill().unwrap();
    launcher.wait().unwrap();
    wait_for(|| (!process.join("exe").exists()).then_some(()));
}

#[test]
fn a_loader_that_is_not_part_of_the_system_is_refused() {
    let fake = Fake::new("");
    let mut program = std::fs::read(&fake.enabled.executable).unwrap();
    let known = b"/lib64/ld-linux";
    let at = program
        .windows(known.len())
        .position(|part| part == known)
        .unwrap();
    let folder = tempfile::tempdir_in("/tmp").unwrap();
    let mut other = folder
        .path()
        .join("ld")
        .into_os_string()
        .into_encoded_bytes();
    std::fs::copy("/lib64/ld-linux-x86-64.so.2", folder.path().join("ld")).unwrap();
    other.push(0);
    program[at..at + other.len()].copy_from_slice(&other);
    std::fs::remove_file(&fake.enabled.executable).unwrap();
    std::fs::write(&fake.enabled.executable, program).unwrap();
    let Err(Failure::Core { reason, .. }) = fake.run_in(&SystemSandbox, &|| false).0 else {
        panic!();
    };
    assert!(
        kernel_is_old() || reason.contains("loader outside"),
        "{reason}"
    );
}

fn with_program(steps: &[&str]) -> Fake {
    let step = run(steps);
    Fake::with_program(&greeted(&format!("{step}\ntell\n{INVALID}")))
}

fn ran(fake: &Fake) -> serde_json::Value {
    serde_json::from_str(said(fake).trim()).unwrap()
}

#[test]
fn a_program_is_confined_like_the_addon_and_can_open_the_input_by_its_path() {
    if kernel_is_old() {
        return;
    }
    let mut fake = with_program(&["probe-as-program"]);
    fake.limits.memory = 200 << 20;
    let input = fake.home.path().join("in.heic");
    let before = std::fs::metadata(&input).unwrap();
    let answer = ran(&fake);
    let told = answer["errors"].as_str().unwrap();
    assert!(!told.contains("FAIL"), "{told}");
    assert_eq!(number(told, "checks:"), 85, "{told}");
    assert_eq!(answer["exit"], 0);
    let after = std::fs::metadata(&input).unwrap();
    assert_eq!(before.permissions(), after.permissions());
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    assert_eq!(std::fs::read(&input).unwrap(), b"input");
}

#[test]
fn a_program_reads_the_input_and_writes_the_output() {
    if kernel_is_old() {
        return;
    }
    let step = run(&["/proc/self/fd/3"]);
    let done = r#"say 1 {"type":"done"}"#;
    let fake = Fake::with_program(&greeted(&format!("{step}\nhear ran\n{done}")));
    let Ok(Finished::Converted(staging)) = fake.run_in(&SystemSandbox, &|| false).0 else {
        panic!();
    };
    assert_eq!(std::fs::read(staging.output()).unwrap(), b"input");
}

#[test]
fn an_addon_and_its_program_share_the_memory_of_the_job() {
    if kernel_is_old() {
        return;
    }
    let mut fake = with_program(&["eat-memory"]);
    fake.limits.memory = 200 << 20;
    let answer = ran(&fake);
    let alone = number(answer["errors"].as_str().unwrap(), "memory:");
    assert!((100..200).contains(&alone), "{alone}");

    let step = run(&["eat-memory"]);
    let mut fake = Fake::with_program(&greeted(&format!("keep 100\n{step}\ntell\n{INVALID}")));
    fake.limits.memory = 200 << 20;
    let answer = ran(&fake);
    let shared = number(answer["errors"].as_str().unwrap(), "memory:");
    assert!(shared + 99 <= alone, "{shared} and {alone}");

    let step = run(&["sleep 3000"]);
    let script = format!("{step}\nsleep 500\neat-memory\nhear ran\neat-memory\n{INVALID}");
    let mut fake = Fake::with_program(&greeted(&script));
    fake.limits.memory = 200 << 20;
    let text = said(&fake);
    let eaten: Vec<u64> = text.lines().map(|line| number(line, "memory:")).collect();
    assert!(eaten[0] <= 2 && eaten[1] >= 100, "{eaten:?}");
}

#[test]
fn a_program_that_passes_a_limit_ends_the_job() {
    for (steps, wanted) in [
        ("write big 2000000", "addon-output-rejected"),
        ("raise 24", "addon-timeout"),
    ] {
        assert_eq!(code(&with_program(&[steps])), on_this_kernel(wanted));
    }
}

#[test]
fn a_program_is_confirmed_in_the_sandbox() {
    if kernel_is_old() {
        return;
    }
    let mut fake = Fake::with_program("");
    let found = fake.confirm(&SystemSandbox).unwrap().unwrap();
    assert!(found.version.contains("2.5.1"));
    assert_eq!(fake.left_behind(), 0);
    let program = fake.enabled.program.clone().unwrap();
    std::fs::remove_file(&program).unwrap();
    std::fs::write(&program, "#!/bin/sh\necho 2.5.1\n".repeat(9)).unwrap();
    fake.enabled.program = Some(program);
    let failure = fake.confirm(&SystemSandbox).unwrap_err();
    assert_eq!(failure.code(), "program-missing");
}

#[test]
fn an_addon_with_a_program_still_cannot_open_the_input_by_its_path() {
    if kernel_is_old() {
        return;
    }
    let mut fake = Fake::with_program("");
    let input = fake.home.path().join("in.heic");
    let script = greeted(&format!("probe {}\n{INVALID}", input.display()));
    std::fs::write(fake.enabled.folder.join("script"), script).unwrap();
    fake.limits.memory = 200 << 20;
    let text = said(&fake);
    assert!(text.contains("checks: "), "{text}");
    assert!(!text.contains("FAIL"), "{text}");
}
