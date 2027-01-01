use super::*;

#[test]
fn styled_text_is_accepted_up_to_the_limit_and_refused_past_it() {
    let mut budget = ReadBudget::default();
    budget.styled_text(6, 10).expect("under the limit");
    budget.styled_text(4, 10).expect("at the limit");
    let error = budget.styled_text(1, 10).expect_err("past the limit");
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}
