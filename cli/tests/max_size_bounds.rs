use super::images_support::{gradient, write_image};
use crate::common::{iqleb, stderr_of};

fn convert_with(limit: &str) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &gradient(8, 8));
    iqleb()
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(dir.path().join("out.jpg"))
        .args(["--max-size", limit])
        .output()
        .expect("run iqleb")
}

const TOO_LARGE_TAIL: &str =
    "is too large: the largest accepted size is 18,446,744,073,709,551,615 bytes.";

#[test]
fn the_largest_size_of_each_unit_is_accepted_and_one_more_is_refused() {
    let cases = [
        ("18446744073709551615", "18446744073709551616"),
        ("18446744073709551615B", "18446744073709551616B"),
        ("18446744073709551KB", "18446744073709552KB"),
        ("18446744073709MB", "18446744073710MB"),
        ("18446744073GB", "18446744074GB"),
        ("18014398509481983KiB", "18014398509481984KiB"),
        ("17592186044415MiB", "17592186044416MiB"),
        ("17179869183GiB", "17179869184GiB"),
    ];
    for (largest, over) in cases {
        let accepted = convert_with(largest);
        assert!(
            accepted.status.success(),
            "{largest}: {}",
            stderr_of(&accepted)
        );
        let refused = convert_with(over);
        assert_eq!(refused.status.code(), Some(2), "{over}");
        let expected = format!("--max-size '{over}' {TOO_LARGE_TAIL}");
        assert!(
            stderr_of(&refused).contains(&expected),
            "{over}: {}",
            stderr_of(&refused)
        );
    }
}

#[test]
fn a_zero_size_is_refused_with_the_singular_noun() {
    for limit in ["0", "0B", "0KB", "0GiB"] {
        let output = convert_with(limit);
        assert_eq!(output.status.code(), Some(2), "{limit}");
        assert!(
            stderr_of(&output).contains(": --max-size must be at least 1 byte.\n"),
            "{limit}: {}",
            stderr_of(&output)
        );
    }
}
