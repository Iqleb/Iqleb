use super::images_support::{gradient, write_image};
use crate::common::{run_on_two, stderr_of, stdout_of};
use std::collections::BTreeSet;

const TAIL: &str = ": even quality 1 gives a larger JPEG. Iqleb doesn't resize or crop to meet a size, so raise the limit.";

fn convert(limit: &str, extra: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &gradient(40, 30));
    let args = [&["convert", "--max-size", limit], extra, &["-o"]].concat();
    run_on_two(&args, dir.path().join("out.jpg"), &input)
}

#[test]
fn the_unattainable_limit_is_counted_with_a_singular_noun_and_separators() {
    for (limit, written) in [("1", "1 byte"), ("5", "5 bytes"), ("1B", "1 byte")] {
        let output = convert(limit, &[]);
        assert_eq!(output.status.code(), Some(1), "{limit}");
        let expected = format!("Can't fit 40×30 px within {written}{TAIL}");
        assert!(
            stderr_of(&output).contains(&expected),
            "{limit}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn structured_fields_of_the_refusal_keep_their_keys_and_the_success_report_keeps_a_plain_integer() {
    let output = convert("1", &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let entry = &json["results"][0];
    assert_eq!(entry["errorKind"], "write-failed");
    let keys: BTreeSet<&str> = entry["errorFields"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from(["detail", "detailTag", "innerMessage", "path"])
    );
    assert_eq!(entry["errorFields"]["detailTag"], "image-refused");
    let sentence = format!("Can't fit 40×30 px within 1 byte{TAIL}");
    assert_eq!(entry["errorFields"]["detail"], sentence);
    assert_eq!(entry["errorFields"]["innerMessage"], sentence);

    let ok = convert("20KB", &["--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&ok)).unwrap();
    assert_eq!(json["results"][0]["image"]["maxBytes"], 20_000);
}
