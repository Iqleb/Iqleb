use super::*;

pub(crate) fn run_explorer(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let mut release = false;
    let mut probe = false;
    let mut out_dir = repo_root.join("dist").join("iqleb-win11-dev");
    let mut forwarded = Vec::new();
    let mut in_forward = false;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if in_forward {
            forwarded.push(arg.as_str());
        } else if arg == "--" {
            in_forward = true;
        } else if arg == "--release" {
            release = true;
        } else if arg == "--probe" {
            probe = true;
        } else if arg == "--out-dir" {
            let val = iter
                .next()
                .ok_or_else(|| "--out-dir requires a directory path".to_string())?;
            out_dir = PathBuf::from(val);
        } else if !arg.starts_with('-') {
            forwarded.push(arg.as_str());
        }
    }

    let mut cargo_args = vec!["build", "-p", "iqleb-shell-ext"];
    if release {
        cargo_args.push("--release");
    }
    run_command(&repo_root, "cargo", &cargo_args)?;

    let profile_dir = if release { "release" } else { "debug" };
    let staged_dll = stage_shell_extension(&repo_root, profile_dir, &out_dir)?;

    println!("Staged shell extension DLL: {}", staged_dll.display());

    if probe || !forwarded.is_empty() {
        if cfg!(windows) {
            let mut probe_args = vec![
                "run",
                "-p",
                "iqleb-shell-ext",
                "--bin",
                "iqleb-menu-probe",
                "--",
                "--in-proc",
                "--dll",
            ];
            let staged_dll_str = staged_dll.to_string_lossy();
            probe_args.push(&staged_dll_str);
            if forwarded.is_empty() {
                let default_fixture = repo_root.join("data/test_datasets/images/sample.jpg");
                if default_fixture.exists() {
                    let fixture_str = default_fixture.to_string_lossy();
                    let mut probe_args_with_fixture = probe_args.clone();
                    probe_args_with_fixture.push(&fixture_str);
                    run_command(&repo_root, "cargo", &probe_args_with_fixture)?;
                } else {
                    println!(
                        "No sample file found for probe. Specify file arguments to probe menus."
                    );
                }
            } else {
                probe_args.extend(forwarded);
                run_command(&repo_root, "cargo", &probe_args)?;
            }
        } else {
            println!(
                "Note: in-proc menu probing is Windows-only; shell extension compiled and staged."
            );
        }
    } else {
        println!("To probe menus in-proc:  cargo xtask run explorer -- <files>");
        println!(
            "To register context menu:  {}\\iqleb-app.exe register-context-menu",
            out_dir.display()
        );
    }

    Ok(())
}
