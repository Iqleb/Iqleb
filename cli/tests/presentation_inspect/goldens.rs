use super::support::{deck_file, golden, DECKS};
use crate::common::{run_on, stderr_of};

#[test]
fn inspect_json_matches_the_golden_file_for_every_corpus_deck() {
    let directory = tempfile::tempdir().expect("tempdir");
    for deck in DECKS {
        let input = deck_file(directory.path(), deck);
        let output = run_on(&["inspect", "--json"], &input);
        assert!(output.status.success(), "{deck}: {}", stderr_of(&output));
        let actual: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("inspection JSON");
        let path = golden(deck);
        if std::env::var_os("IQLEB_BLESS_GOLDENS").is_some() {
            let mut text = serde_json::to_string_pretty(&actual).expect("render golden");
            text.push('\n');
            std::fs::write(&path, text).expect("write golden");
            continue;
        }
        let expected: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
        )
        .expect("golden JSON");
        assert_eq!(
            actual, expected,
            "{deck}: inspect --json drifted from {}; rerun with IQLEB_BLESS_GOLDENS=1 after checking the change",
            path.display()
        );
    }
}
