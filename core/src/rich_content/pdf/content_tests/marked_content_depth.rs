use super::graphics_state::defect_result;
use super::*;
use crate::test_support::Lcg;

fn opener(rng: &mut Lcg) -> String {
    match rng.next() % 3 {
        0 => "/Span BMC".to_string(),
        1 => "/P BDC".to_string(),
        _ => format!("/P <</MCID {}>> BDC", rng.next() % 50),
    }
}

fn nested(opener: &dyn Fn(usize) -> String, depth: usize) -> String {
    let opens = (0..depth).map(opener).collect::<Vec<_>>().join(" ");
    format!("{opens} {}{}", line(72, 700, "Kept"), " EMC".repeat(depth))
}

type Opener = Box<dyn Fn(usize) -> String>;

fn openers() -> Vec<(&'static str, Opener)> {
    vec![
        ("BMC", Box::new(|_| "/Span BMC".to_string())),
        ("BDC name", Box::new(|_| "/P /Tag BDC".to_string())),
        (
            "BDC properties",
            Box::new(|index| format!("/P <</MCID {index}>> BDC")),
        ),
        ("seeded", {
            let mut seed = Lcg(7);
            let picks: Vec<String> = (0..=MAX_MARKED_CONTENT_DEPTH)
                .map(|_| opener(&mut seed))
                .collect();
            Box::new(move |index| picks[index].clone())
        }),
    ]
}

#[test]
fn marked_content_nesting_at_the_limit_converts() {
    for (name, opener) in openers() {
        let content = nested(opener.as_ref(), MAX_MARKED_CONTENT_DEPTH);
        assert_eq!(
            defect_result(&[&content], "").expect(name),
            ["Kept"],
            "{name}"
        );
    }
}

#[test]
fn marked_content_nesting_past_the_limit_is_refused() {
    for (name, opener) in openers() {
        let content = nested(opener.as_ref(), MAX_MARKED_CONTENT_DEPTH + 1);
        let error = defect_result(&[&content], "").expect_err(name);
        assert_eq!(error.code(), SafetyCode::LimitExceeded, "{name}");
        assert_eq!(error.resource(), Some("marked-content depth"), "{name}");
    }
}

#[test]
fn the_marked_content_limit_holds_after_surplus_ends() {
    let surplus = "EMC ".repeat(40);
    let at_limit = nested(&|_| "/P BDC".to_string(), MAX_MARKED_CONTENT_DEPTH);
    assert_eq!(
        defect_result(&[&format!("{surplus}{at_limit}")], "").expect("surplus ends are ignored"),
        ["Kept"]
    );
    let past = nested(&|_| "/P BDC".to_string(), MAX_MARKED_CONTENT_DEPTH + 1);
    let error = defect_result(&[&format!("{surplus}{past}")], "").expect_err("past the limit");
    assert_eq!(error.resource(), Some("marked-content depth"));
}

#[test]
fn closed_sections_do_not_count_toward_the_limit() {
    let sections = "/P BDC EMC ".repeat(MAX_MARKED_CONTENT_DEPTH * 4);
    assert_eq!(
        defect_result(&[&format!("{sections}{}", line(72, 700, "Kept"))], "").expect("flat"),
        ["Kept"]
    );
}
