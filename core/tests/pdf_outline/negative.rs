use super::support::{
    built_outline, fixture, heading_lines, list_lines, markdown, outline, pdf_bytes,
};

const WORDS: [&str; 16] = [
    "river", "stone", "quiet", "market", "winter", "garden", "silver", "bridge", "morning",
    "harbor", "lantern", "meadow", "copper", "window", "forest", "candle",
];

struct Seed(u64);

impl Seed {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % bound
    }
}

fn body_only_content(seed: &mut Seed) -> String {
    let size = [9, 10, 11, 12, 14][seed.next(5)];
    let lines = 4 + seed.next(30);
    let mut content = String::new();
    for index in 0..lines {
        let words = 2 + seed.next(10);
        let mut text: Vec<&str> = (0..words).map(|_| WORDS[seed.next(WORDS.len())]).collect();
        let last = text.len() - 1;
        let sentence = format!("{}.", text[last]);
        text[last] = &sentence;
        let x = 72 + 18 * seed.next(3);
        content.push_str(&format!(
            "BT /F1 {size} Tf {x} {} Td ({}) Tj ET\n",
            740 - 16 * index,
            text.join(" ")
        ));
    }
    content
}

#[test]
fn body_text_only_pages_have_no_heading_and_no_list_item() {
    let source = fixture("body-only.pdf");
    let outline = outline(&source);

    assert!(outline.headings.is_empty() && outline.items.is_empty());
    let markdown = markdown(&source);
    assert!(heading_lines(&markdown).is_empty() && list_lines(&markdown).is_empty());
}

#[test]
fn a_seeded_set_of_body_only_pdfs_has_a_zero_false_positive_rate() {
    let mut seed = Seed(4124);
    let mut inferred = 0;
    for _ in 0..200 {
        let content = body_only_content(&mut seed);
        let outline = built_outline(&pdf_bytes(&content, "", &[]));
        inferred += outline.headings.len() + outline.items.len();
    }

    assert_eq!(inferred, 0);
}
