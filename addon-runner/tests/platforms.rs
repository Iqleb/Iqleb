use iqleb_addon_runner::{why_not, Failure, Refusing};

use crate::common::Fake;

#[test]
fn every_system_without_a_sandbox_says_so_by_name() {
    assert!(why_not("macos").contains("not available on macOS yet"));
    assert!(why_not("windows").contains("not available on Windows yet"));
    assert!(why_not("linux").contains("64-bit x86"));
}

fn nothing_starts(sandbox: &dyn iqleb_addon_runner::Sandbox) {
    assert_eq!(
        sandbox.unavailable().as_deref(),
        Some(why_not(std::env::consts::OS))
    );
    let fake = Fake::new("write ../started 1\nhang");
    let Err(Failure::Core { code, reason, .. }) = fake.run_in(sandbox, &|| false).0 else {
        panic!();
    };
    assert_eq!(code, "sandbox-unavailable");
    assert_eq!(reason, why_not(std::env::consts::OS));
    assert_eq!(fake.left_behind(), 0);
    let failure = Fake::with_program("").confirm(sandbox).unwrap_err();
    assert_eq!(failure.code(), "sandbox-unavailable");
}

#[test]
fn the_refusal_starts_nothing() {
    nothing_starts(&Refusing);
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
#[test]
fn no_addon_starts_on_this_system() {
    nothing_starts(&iqleb_addon_runner::SystemSandbox);
}
