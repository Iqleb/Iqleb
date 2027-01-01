use super::body::{CELLS_BUILT, MAX_MODEL_NODES};
use super::read_fb2_bytes;
use crate::document_security::{WorkControl, XmlLimits};
use crate::test_support::Xorshift;

impl Xorshift {
    fn element(&mut self, attributes: &str) -> String {
        let tag = ["td", "th"][self.index(2)];
        let length = self.index(3);
        let text = self.word(length);
        format!("<{tag}{attributes}>{text}</{tag}>")
    }

    fn row(&mut self, length: usize, attributes: &str) -> String {
        let inner: String = (0..length).map(|_| self.element(attributes)).collect();
        format!("<tr>{inner}</tr>")
    }
}

fn first_family(seed: &mut Xorshift, items: usize) -> String {
    let mut rows = seed.row(items, "");
    rows.extend((0..items).map(|_| seed.row(1, "")));
    rows
}

fn second_family(seed: &mut Xorshift, items: usize) -> String {
    (0..items)
        .map(|_| {
            let extent = 48 + seed.index(16);
            seed.row(1, &format!(" colspan=\"{extent}\""))
        })
        .collect()
}

fn steps_of_a_refused_book(rows: &str) -> u64 {
    let book =
        format!("<FictionBook><body><section><table>{rows}</table></section></body></FictionBook>");
    CELLS_BUILT.with(|built| built.set(0));
    let error = read_fb2_bytes(
        book.into_bytes(),
        &XmlLimits::default(),
        &WorkControl::default(),
    )
    .expect_err("the book is over the model limit");
    assert_eq!(error.code().as_str(), "limit-exceeded");
    CELLS_BUILT.with(std::cell::Cell::get)
}

fn assert_bounded(family: fn(&mut Xorshift, usize) -> String, items: usize, bound: u64) {
    let mut seed = Xorshift(0x9e37_79b9);
    let small = steps_of_a_refused_book(&family(&mut seed, items));
    assert!(small <= bound, "{small}");
    let large = steps_of_a_refused_book(&family(&mut seed, 8 * items));
    assert!(large <= 8 * small + 64, "{small} then {large}");
}

#[test]
fn the_first_seeded_family_builds_in_step_with_the_file() {
    assert_bounded(first_family, 600, 4 * 600);
}

#[test]
fn the_second_seeded_family_stops_at_the_model_limit() {
    assert_bounded(second_family, 8000, MAX_MODEL_NODES / 2 + 64);
}

#[test]
fn the_model_limit_itself_is_accepted() {
    let read = |length: u64| {
        let inner = "<td/>".repeat(length as usize);
        let book = format!(
            "<FictionBook><body><section><table><tr>{inner}</tr></table></section></body></FictionBook>"
        );
        read_fb2_bytes(
            book.into_bytes(),
            &XmlLimits::default(),
            &WorkControl::default(),
        )
    };
    assert!(read(MAX_MODEL_NODES / 2).is_ok());
    assert!(read(MAX_MODEL_NODES / 2 + 1).is_err());
}
