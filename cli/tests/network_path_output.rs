use crate::common;

use common::{iqleb, stderr_of, write_file};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;

const CSV: &str = "id,name\n1,a\n2,b\n";

fn network_spelling(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    let (drive, rest) = text.split_once(':')?;
    let network = PathBuf::from(format!(r"\\localhost\{drive}${rest}"));
    network.exists().then_some(network)
}

fn convert(dir: &Path, args: &[&OsStr]) -> Output {
    iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(args)
        .output()
        .unwrap()
}

fn assert_refused(output: &Output) {
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(output));
    let text = format!("{}{}", stderr_of(output), common::stdout_of(output));
    assert!(text.contains("same as the input file"), "{text}");
}

#[test]
fn an_output_that_names_the_input_through_a_network_path_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "a.csv", CSV);
    let png = crate::images_support::write_image(
        dir.path(),
        "p.png",
        &crate::images_support::flat(8, [200, 30, 30, 255]),
    );
    let Some(network) = network_spelling(&csv) else {
        return;
    };
    let folder = network.parent().unwrap();
    let to_tsv = ["--to".as_ref(), "tsv".as_ref(), "-o".as_ref()];
    let pixels = std::fs::read(&png).unwrap();
    for args in [
        [&[csv.as_os_str()][..], &to_tsv, &[network.as_os_str()]].concat(),
        [&[network.as_os_str()][..], &to_tsv, &[csv.as_os_str()]].concat(),
        vec![png.as_os_str(), "--output-dir".as_ref(), folder.as_os_str()],
    ] {
        assert_refused(&convert(
            dir.path(),
            &[&args[..], &["--dry-run".as_ref()]].concat(),
        ));
        assert_refused(&convert(dir.path(), &args));
        assert_eq!(std::fs::read_to_string(&csv).unwrap(), CSV);
        assert_eq!(std::fs::read(&png).unwrap(), pixels);
    }
}

#[test]
fn a_combined_icon_that_names_an_input_through_a_network_path_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let local = crate::images_support::write_image(
        dir.path(),
        "a.ico",
        &crate::images_support::flat(16, [200, 30, 30, 255]),
    );
    let Some(network) = network_spelling(&local) else {
        return;
    };
    let before = std::fs::read(&local).unwrap();
    let args = [
        local.as_os_str(),
        "--combine".as_ref(),
        "-o".as_ref(),
        network.as_os_str(),
    ];
    assert_refused(&convert(
        dir.path(),
        &[&args[..], &["--dry-run".as_ref()]].concat(),
    ));
    assert_refused(&convert(dir.path(), &args));
    assert_eq!(std::fs::read(&local).unwrap(), before);
}

#[test]
fn a_hard_link_of_the_input_under_another_name_is_still_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", CSV);
    let link = dir.path().join("b.tsv");
    std::fs::hard_link(&input, &link).unwrap();
    let output = convert(
        dir.path(),
        &[
            input.as_os_str(),
            "-o".as_ref(),
            link.as_os_str(),
            "--overwrite".as_ref(),
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(std::fs::read_to_string(&input).unwrap(), CSV);
}

#[test]
fn a_hard_link_with_the_same_name_in_another_folder_is_still_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = crate::images_support::flat(8, [200, 30, 30, 255]);
    let input = crate::images_support::write_image(dir.path(), "p.png", &pixels);
    let folder = dir.path().join("copy");
    std::fs::create_dir(&folder).unwrap();
    std::fs::hard_link(&input, folder.join("p.png")).unwrap();
    let before = std::fs::read(&input).unwrap();
    for extra in ["--skip-existing", "--overwrite"] {
        let output = convert(
            dir.path(),
            &[
                input.as_os_str(),
                "--output-dir".as_ref(),
                folder.as_os_str(),
                extra.as_ref(),
            ],
        );
        assert!(output.status.success(), "{extra}: {}", stderr_of(&output));
        assert_eq!(std::fs::read(&input).unwrap(), before);
    }
}
