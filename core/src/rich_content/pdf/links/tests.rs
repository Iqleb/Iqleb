use super::*;
use crate::document_security::CancellationToken;

fn text_item() -> TextItem {
    TextItem {
        text: "word".to_string(),
        x_emu: 0,
        y_emu: 0,
        width_emu: 100,
        height_emu: 10,
        faces: Vec::new(),
        extents: Vec::new(),
        links: Vec::new(),
        mcid: None,
    }
}

fn page_link() -> PageLink {
    PageLink {
        left: 0,
        right: 100,
        top: 0,
        bottom: 10,
        link: Link {
            target: "https://example.com/".to_string(),
            title: None,
        },
    }
}

#[test]
fn a_cancelled_control_stops_the_link_pass_at_the_first_text_item() {
    let token = CancellationToken::new();
    token.cancel();
    let cancelled = WorkControl::without_deadline(token);
    let live = WorkControl::default();
    let mut budget = PdfBudget::new(ProcessingLimits::default().pdf, &live);
    let mut text = vec![text_item()];

    let error = apply_links(&mut text, &[page_link()], &mut budget, &cancelled).unwrap_err();

    assert_eq!(error.code(), SafetyCode::Cancelled);
}

#[test]
fn a_live_control_lets_the_link_pass_finish() {
    let live = WorkControl::default();
    let mut budget = PdfBudget::new(ProcessingLimits::default().pdf, &live);
    let mut text = vec![text_item()];

    apply_links(&mut text, &[page_link()], &mut budget, &live).expect("a live control passes");
}
