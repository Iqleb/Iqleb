use super::*;

#[test]
fn msrv_command_is_exactly_the_ci_check() {
    let MsrvPlan::Run(command) = msrv_plan_for_toolchain("1.89.0", true) else {
        panic!("an available toolchain must plan the check");
    };
    assert_eq!(command.program, "cargo");
    assert_eq!(
        command.args,
        [
            "+1.89.0",
            "check",
            "--workspace",
            "--locked",
            "--all-targets"
        ]
    );
    assert_eq!(command.env_key, "RUSTUP_AUTO_INSTALL");
    assert_eq!(command.env_value, "0");
}

#[test]
fn missing_msrv_toolchain_is_a_named_skip_without_a_cargo_command() {
    let MsrvPlan::Skip(reason) = msrv_plan_for_toolchain("1.89.0", false) else {
        panic!("a missing toolchain must be a skip");
    };
    assert_eq!(
        reason,
        "toolchain 1.89.0 is unavailable; install it explicitly with \
         `rustup toolchain install 1.89.0` and rerun with `--msrv`"
    );
}

#[test]
fn failed_rustup_probe_is_a_failure_not_a_missing_toolchain_skip() {
    let probe = Err("rustup could not start".to_string());
    let MsrvPlan::Fail(error) = msrv_plan_from_probe("1.89.0", probe) else {
        panic!("a failed rustup probe must fail the step");
    };
    assert_eq!(error, "rustup could not start");
}

#[test]
fn rustup_probe_explicitly_disables_toolchain_auto_install() {
    let probe = rustup_probe("1.89.0");
    assert_eq!(probe.program, "rustup");
    assert_eq!(probe.args, ["which", "--toolchain", "1.89.0", "cargo"]);
    assert_eq!(probe.env_key, "RUSTUP_AUTO_INSTALL");
    assert_eq!(probe.env_value, "0");
}
