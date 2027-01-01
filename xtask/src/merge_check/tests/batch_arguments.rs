use super::*;

fn batch(args: &[&str]) -> Result<BatchArgs, String> {
    parse_batch(&owned(args))
}

#[test]
fn batch_collects_heads_in_order_with_defaults() {
    let parsed = batch(&["--batch", "aaa", "bbb", "ccc"]).unwrap();

    assert_eq!(parsed.heads, ["aaa", "bbb", "ccc"]);
    assert_eq!(parsed.base, "main");
    assert!(!parsed.tests && !parsed.bisect);
}

#[test]
fn batch_flags_may_surround_the_heads() {
    let parsed = batch(&[
        "aaa", "--batch", "--tests", "bbb", "--bisect", "--base", "dev",
    ])
    .unwrap();

    assert_eq!(parsed.heads, ["aaa", "bbb"]);
    assert_eq!(parsed.base, "dev");
    assert!(parsed.tests && parsed.bisect);
}

#[test]
fn batch_refuses_bad_input() {
    assert!(batch(&["--batch"]).is_err());
    assert!(batch(&["--batch", "--tests"]).is_err());
    assert!(batch(&["--batch", "a", "--base"]).is_err());
    assert!(batch(&["--batch", "a", "--bogus"]).is_err());
    assert!(batch(&["--batch", "a..b"]).is_err());
    assert!(batch(&["--batch", "a", "--expect-tree", "abcdef0"]).is_err());
}

#[test]
fn single_mode_still_rejects_the_batch_only_flags() {
    assert!(parse_command(&owned(&["--bisect"])).is_err());
    assert_eq!(
        parse_command(&owned(&["pr", "--tests"])).unwrap(),
        Invocation::Single {
            head: "pr".to_string(),
            base: "main".to_string(),
            tests: true,
            pr_body: None
        }
    );
}

#[test]
fn expect_tree_accepts_seven_to_sixty_four_hex_digits() {
    let tree = |digits: usize| owned(&["--expect-tree", &"a".repeat(digits)]);

    assert!(parse_command(&tree(6)).is_err());
    assert!(parse_command(&tree(7)).is_ok());
    assert!(parse_command(&tree(64)).is_ok());
    assert!(parse_command(&tree(65)).is_err());
    assert!(parse_command(&owned(&["--expect-tree", "abcdefg"])).is_err());
    assert!(parse_command(&owned(&["--expect-tree"])).is_err());
}

#[test]
fn expect_tree_takes_a_base_and_nothing_else() {
    assert_eq!(
        parse_command(&owned(&["--expect-tree", "ABCDEF0", "--base", "dev"])).unwrap(),
        Invocation::ExpectTree {
            tree: "abcdef0".to_string(),
            base: "dev".to_string()
        }
    );
    assert!(parse_command(&owned(&["--expect-tree", "abcdef0", "--tests"])).is_err());
    assert!(parse_command(&owned(&["--expect-tree", "abcdef0", "pr"])).is_err());
}
