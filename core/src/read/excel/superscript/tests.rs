use super::*;

fn written(runs: &[(&str, bool)]) -> String {
    let mut text = String::new();
    let mut raised = Raised::default();
    for (run, is_raised) in runs {
        raised.set(*is_raised, text.len());
        text.push_str(run);
        raised.set(false, text.len());
    }
    raised.apply(text)
}

#[test]
fn every_mapped_character_is_raised() {
    assert_eq!(
        written(&[("x", false), ("0123456789+-−=()n i", true)]),
        "x⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾ⁿ ⁱ"
    );
}

#[test]
fn a_run_with_one_unmapped_character_stays_plain() {
    for run in ["st", "TM", "a+b", "1,2", "٣"] {
        assert_eq!(written(&[("1", false), (run, true)]), format!("1{run}"));
    }
}

#[test]
fn touching_runs_are_judged_as_one() {
    assert_eq!(written(&[("10", false), ("-", true), ("3", true)]), "10⁻³");
    assert_eq!(written(&[("2", false), ("1", true), ("st", true)]), "21st");
}

#[test]
fn text_with_nothing_beside_the_raised_run_stays_plain() {
    assert_eq!(written(&[("3", true)]), "3");
    assert_eq!(written(&[(" ", false), ("3", true), ("\n", false)]), " 3\n");
    assert_eq!(written(&[("14", true), ("C", false)]), "¹⁴C");
}

#[test]
fn a_run_of_more_than_64_characters_stays_plain() {
    let longest = "2".repeat(64);
    let longer = "2".repeat(65);
    assert_eq!(
        written(&[("x", false), (&longest, true)]),
        format!("x{}", "²".repeat(64))
    );
    assert_eq!(
        written(&[("x", false), (&longer, true)]),
        format!("x{longer}")
    );
}
