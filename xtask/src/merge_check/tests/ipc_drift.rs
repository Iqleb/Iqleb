use super::support::*;
use super::*;

const IPC_DRIFT: &str =
    "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.2s\n     \
    Running `target/debug/gen-ipc-contract --check`\n\
    /w/src/ipc.generated.ts has drifted from the Rust IPC contract\n";

fn ipc_steps() -> Vec<Step> {
    vec![step("ipc-contract", Vec::new())]
}

#[test]
fn ipc_drift_red_on_both_base_and_head_is_inherited() {
    let repo = diverged(("feature", "x"), ("ipc-contract.txt", IPC_DRIFT));

    let checked = check(repo.path(), "main", "HEAD", &ipc_steps(), &file_runner).unwrap();
    let found = findings(checked);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, Verdict::Inherited);
    assert_eq!(
        found[0].keys,
        ["error: ipc-contract: /w/src/ipc.generated.ts has drifted from the Rust IPC contract"]
    );
}

#[test]
fn ipc_drift_with_a_different_message_than_the_base_is_introduced() {
    let repo = Repo::new();
    commit_file(repo.path(), "ipc-contract.txt", IPC_DRIFT);
    repo.branch_from_main("pr");
    commit_file(
        repo.path(),
        "ipc-contract.txt",
        "/w/src/ipc.generated.ts is missing\n",
    );
    repo.checkout("main");
    commit_file(repo.path(), "unrelated", "x");
    repo.publish_main();
    repo.checkout("pr");

    let found = findings(check(repo.path(), "main", "HEAD", &ipc_steps(), &file_runner).unwrap());

    assert_eq!(found[0].verdict, Verdict::Introduced);
    assert_eq!(
        found[0].keys,
        ["error: ipc-contract: /w/src/ipc.generated.ts is missing"]
    );
}

#[test]
fn ipc_step_output_drops_the_worktree_path_and_cargo_status_lines() {
    let ipc = &ipc_steps()[0];
    let output = "   Compiling x v0.1.0\n/tmp/wt/src/ipc.generated.ts has drifted\n";

    assert_eq!(
        step_output(ipc, Path::new("/tmp/wt"), output),
        "error: ipc-contract: /src/ipc.generated.ts has drifted\n"
    );
    let compile_error = diag("unused", "a.rs", 1);
    assert_eq!(
        step_output(ipc, Path::new("/tmp/wt"), &compile_error),
        compile_error
    );
    let other = step("clippy", Vec::new());
    assert_eq!(
        step_output(&other, Path::new("/tmp/wt"), "boom\n"),
        "boom\n"
    );
}

#[test]
fn generated_file_steps_key_their_spanless_drift_message_like_the_ipc_contract() {
    for name in ["frontend-formats", "agent-skills"] {
        let drift = step(name, Vec::new());
        let output = "   Compiling x v0.1.0\n/tmp/wt/src/formats.generated.ts is stale\n";

        assert_eq!(
            step_output(&drift, Path::new("/tmp/wt"), output),
            format!("error: {name}: /src/formats.generated.ts is stale\n")
        );
    }
}
