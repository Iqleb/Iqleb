use super::*;

#[test]
fn default_out_dir_is_inside_the_repository() {
    let root = Path::new("repo");
    assert_eq!(
        parse_out_dir(&[], root).unwrap(),
        root.join("scripts/linux")
    );
}

#[test]
fn explicit_out_dir_overrides_the_default() {
    let args = ["--out-dir".to_string(), "elsewhere".to_string()];
    assert_eq!(
        parse_out_dir(&args, Path::new("repo")).unwrap(),
        PathBuf::from("elsewhere")
    );
}
