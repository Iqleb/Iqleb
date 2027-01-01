use std::path::Path;

use super::*;

fn shipped() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../THIRD-PARTY-NOTICES.md");
    std::fs::read_to_string(path).expect("the shipped notices are at the repository root")
}

#[test]
fn the_command_returns_the_notices_the_window_ships() {
    assert_eq!(third_party_notices(), shipped());
    assert!(third_party_notices().starts_with("# Third-party notices\n"));
    assert!(third_party_notices().contains("## Rust package licences"));
}
