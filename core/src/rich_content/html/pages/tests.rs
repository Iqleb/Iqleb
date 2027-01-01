use super::*;

#[test]
fn no_element_is_built_after_a_limit_is_reached() {
    let nested: String = (0..400).map(|at| format!("<b id={at}>")).collect();
    let budget = Rc::new(Budget::default());
    let pages = Pages::new(&budget);
    pages.feed(&format!("<p>{nested}{}", "<p>x".repeat(400)));
    assert_eq!(
        budget.exceeded().map(|(name, _)| name),
        Some("nesting depth")
    );
    assert!(pages.finish().nodes.len() < 500);
}
