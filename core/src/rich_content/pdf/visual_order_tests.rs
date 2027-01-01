use super::test_support::*;
use super::*;

pub(super) const TYPE0: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAA+DejaVuSans /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>";
pub(super) const DESCENDANT: &str = "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAA+DejaVuSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 500 >>";

pub(super) struct Line {
    pub(super) text: String,
    pub(super) direction: TextDirection,
    pub(super) run_direction: Option<TextDirection>,
}

pub(super) fn pdf(placements: &[(f64, f64, &str)]) -> Vec<u8> {
    sized_pdf(placements, 12.0)
}

fn sized_pdf(placements: &[(f64, f64, &str)], size: f64) -> Vec<u8> {
    let mut alphabet: Vec<char> = placements
        .iter()
        .flat_map(|(_, _, text)| text.chars())
        .collect();
    alphabet.sort_unstable();
    alphabet.dedup();
    let code = |character: char| alphabet.binary_search(&character).unwrap() + 1;
    let entries: String = alphabet
        .iter()
        .map(|character| {
            let mut units = [0u16; 2];
            let destination: String = character
                .encode_utf16(&mut units)
                .iter()
                .map(|unit| format!("{unit:04X}"))
                .collect();
            format!("<{:04X}> <{destination}>\n", code(*character))
        })
        .collect();
    let map = cmap(
        TWO_BYTE_CODES,
        &format!("{} beginbfchar\n{entries}endbfchar", alphabet.len()),
    );
    let content: String = placements
        .iter()
        .map(|(x, y, text)| {
            let hex: String = text.chars().map(|c| format!("{:04X}", code(c))).collect();
            format!("BT /F1 {size} Tf {x} {y} Td <{hex}> Tj ET\n")
        })
        .collect();
    font_pdf(&content, &[TYPE0, &map, DESCENDANT])
}

pub(super) fn lines(data: &[u8]) -> Vec<Line> {
    let report = parse_pdf(data, &ProcessingLimits::default(), &WorkControl::default())
        .expect("the PDF converts");
    let mut found = Vec::new();
    for page in report.document.pages {
        let DocumentPageContent::Semantic(elements) = page.content else {
            continue;
        };
        for element in elements {
            let paragraphs = match element.content {
                PageElementContent::Paragraph(paragraph) => vec![paragraph],
                PageElementContent::Table(table) => table
                    .rows
                    .into_iter()
                    .flat_map(|row| row.cells)
                    .flat_map(|cell| cell.paragraphs)
                    .collect(),
                PageElementContent::Image(_) => Vec::new(),
            };
            for paragraph in paragraphs {
                found.push(Line {
                    text: paragraph.runs.iter().map(|run| run.text.as_str()).collect(),
                    direction: paragraph.style.direction,
                    run_direction: paragraph.runs[0].style.direction,
                });
            }
        }
    }
    found
}

fn single(visual: &str) -> Line {
    let mut found = lines(&pdf(&[(72.0, 700.0, visual)]));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

pub(super) fn assert_right_to_left(line: &Line, logical: &str) {
    assert_eq!(line.text, logical);
    assert_eq!(line.direction, TextDirection::RightToLeft);
    assert_eq!(line.run_direction, Some(TextDirection::RightToLeft));
}

fn assert_left_to_right(line: &Line, logical: &str) {
    assert_eq!(line.text, logical);
    assert_eq!(line.direction, TextDirection::LeftToRight);
    assert_eq!(line.run_direction, None);
}

#[test]
fn a_hebrew_line_drawn_in_visual_order_reads_in_logical_order() {
    assert_right_to_left(&single("טסקט והז םלוע םולש"), "שלום עולם זהו טקסט");
}

#[test]
fn a_mixed_line_keeps_its_word_order_and_follows_the_first_strong_letter() {
    assert_right_to_left(
        &single("םלוע םולש hello תירבע mixed 123 end"),
        "שלום עולם hello עברית mixed 123 end",
    );
}

#[test]
fn a_number_inside_a_right_to_left_line_keeps_its_digits_in_order() {
    assert_right_to_left(&single("םילקש 100 ריחמ"), "מחיר 100 שקלים");
}

#[test]
fn an_arabic_line_with_digits_reads_in_logical_order() {
    assert_right_to_left(&single("رابتخا 2024 ابحرم"), "مرحبا 2024 اختبار");
}

#[test]
fn parentheses_around_a_right_to_left_word_are_mirrored_back() {
    assert_right_to_left(&single("םלוע (םולש)"), "(שלום) עולם");
}

#[test]
fn a_latin_line_and_a_cjk_line_are_unchanged() {
    assert_left_to_right(&single("Hello (world) 123"), "Hello (world) 123");
    assert_left_to_right(&single("日本語のテキスト"), "日本語のテキスト");
}

#[test]
fn each_line_of_a_multi_line_right_to_left_paragraph_is_reordered() {
    let found = lines(&pdf(&[
        (72.0, 700.0, "םולש םלוע"),
        (72.0, 680.0, "ריחמ םילקש"),
    ]));
    assert_eq!(found.len(), 2);
    assert_right_to_left(&found[0], "עולם שלום");
    assert_right_to_left(&found[1], "שקלים מחיר");
}

#[test]
fn right_to_left_table_cells_are_reordered() {
    let found = lines(&pdf(&[
        (72.0, 700.0, "םולש"),
        (300.0, 700.0, "םלוע"),
        (72.0, 680.0, "ריחמ"),
        (300.0, 680.0, "םילקש"),
    ]));
    let texts: Vec<&str> = found.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["עולם", "שלום", "שקלים", "מחיר"]);
}

#[test]
fn a_ten_thousand_line_right_to_left_page_reorders_every_line() {
    let text = vec!["םולש"; 40].join(" ");
    let mut placements = Vec::new();
    for index in 0..10_000 {
        placements.push((72.0, 780.0 - f64::from(index) * 0.07, text.as_str()));
    }
    let found = lines(&sized_pdf(&placements, 0.05));
    assert_eq!(found.len(), 10_000);
    assert!(found.iter().all(|line| line.text.starts_with("שלום")));
}

#[test]
fn every_mirrored_pair_is_swapped_back_in_a_right_to_left_line() {
    for (visual, logical) in [
        ("םלוע [םולש]", "[שלום] עולם"),
        ("םלוע {םולש}", "{שלום} עולם"),
        ("םלוע <םולש>", "<שלום> עולם"),
        ("םלוע «םולש»", "«שלום» עולם"),
        ("םלוע ‹םולש›", "‹שלום› עולם"),
        ("[והז] (םלוע) םולש", "שלום (עולם) [זהו]"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn separators_signs_and_terminators_keep_a_number_whole_in_a_right_to_left_line() {
    for (visual, logical) in [
        ("םילקש 1,234.56 ריחמ", "מחיר 1,234.56 שקלים"),
        ("םילקש 50% ריחמ", "מחיר 50% שקלים"),
        ("םילקש $20 ריחמ", "מחיר $20 שקלים"),
        ("םילקש 7- ריחמ", "מחיר -7 שקלים"),
        ("םילקש 12:30 ריחמ", "מחיר 12:30 שקלים"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn digits_after_arabic_letters_stay_one_number() {
    assert_right_to_left(&single("صن 1,234 ابحرم"), "مرحبا 1,234 نص");
    assert_right_to_left(&single("صن ١٢٣ ابحرم"), "مرحبا ١٢٣ نص");
    assert_right_to_left(&single("صن ١٢٫٣٤ ابحرم"), "مرحبا ١٢٫٣٤ نص");
    assert_right_to_left(&single("صن ١٢٬٣٤ ابحرم"), "مرحبا ١٢٬٣٤ نص");
}

#[test]
fn a_number_after_latin_text_stays_left_to_right() {
    assert_left_to_right(&single("hello 123 םולש"), "hello 123 שלום");
}

#[test]
fn a_combining_mark_follows_its_letter() {
    assert_right_to_left(&single("םולָש"), "שָלום");
}

#[test]
fn a_mark_and_a_number_in_extended_forms_keep_their_order() {
    assert_right_to_left(&single("םילקש ٣٤ ריחמ"), "מחיר ٣٤ שקלים");
    assert_right_to_left(&single("םילקש ۱۲ ריחמ"), "מחיר ۱۲ שקלים");
    assert_right_to_left(&single("םילקש 12 ריחמ"), "מחיר 12 שקלים");
    assert_right_to_left(&single("םילקש 5‰ ריחמ"), "מחיר 5‰ שקלים");
    assert_right_to_left(&single("םילקש €5 ריחמ"), "מחיר €5 שקלים");
}

#[test]
fn a_leading_space_of_a_right_to_left_line_is_kept() {
    assert_right_to_left(&single("םולש "), " שלום");
}

#[test]
fn a_combining_mark_takes_the_direction_of_the_letter_before_it() {
    assert_left_to_right(&single("he\u{301} םולש"), "he\u{301} שלום");
    assert_right_to_left(&single("םלוע e\u{301} םולש"), "שלום e\u{301} עולם");
}

#[test]
fn a_separator_before_a_number_is_not_part_of_the_number() {
    assert_right_to_left(&single("ריחמ ,12 םילקש"), "שקלים 12, מחיר");
    assert_right_to_left(&single("صن ,١٢ ابحرم"), "مرحبا ١٢, نص");
}

#[test]
fn a_separator_between_the_last_two_characters_joins_the_number() {
    assert_right_to_left(&single("םולש 1,2"), "1,2 שלום");
}

#[test]
fn terminators_without_a_number_are_neutral() {
    assert_right_to_left(&single("םילקש #% ריחמ"), "מחיר %# שקלים");
}

#[test]
fn a_terminator_at_the_start_of_a_line_joins_the_number_after_it() {
    assert_right_to_left(&single("$20 ריחמ"), "מחיר $20");
}

#[test]
fn a_hyphen_between_digits_keeps_the_number_in_order() {
    assert_right_to_left(&single("םלוע 1-2 םולש"), "שלום 1-2 עולם");
}

#[test]
fn digits_after_arabic_are_arabic_numbers_that_do_not_take_a_percent_sign() {
    assert_right_to_left(&single("صن %50 ابحرم"), "مرحبا 50% نص");
}

#[test]
fn digits_after_latin_inside_an_arabic_line_stay_with_the_latin() {
    assert_right_to_left(&single("صن hello 12 ابحرم"), "مرحبا hello 12 نص");
}

#[test]
fn digits_after_hebrew_that_follows_arabic_take_the_percent_sign() {
    assert_right_to_left(&single("ابحرم םולש %12 םלוע"), "עולם %12 שלום مرحبا");
}

#[test]
fn digits_after_hebrew_in_a_left_to_right_line_move_before_the_word() {
    assert_left_to_right(&single("hello םולש 12"), "hello 12 שלום");
}

#[test]
fn arabic_presentation_forms_and_mathematical_letters_are_arabic_letters() {
    assert_right_to_left(&single("\u{fb50} %50 \u{fb50}"), "\u{0671} 50% \u{0671}");
    assert_right_to_left(
        &single("\u{1ee01} %50 \u{1ee01}"),
        "\u{1ee01} 50% \u{1ee01}",
    );
}

#[test]
fn direction_marks_keep_their_strong_direction() {
    assert_left_to_right(&single("abc \u{200f} םולש"), "abc שלום \u{200f}");
    assert_right_to_left(&single("םולש \u{200e} abc םלוע"), "עולם \u{200e} abc שלום");
    assert_right_to_left(&single("םולש \u{061c} %12 םלוע"), "עולם 12% \u{061c} שלום");
}

#[test]
fn a_direction_mark_alone_does_not_start_a_reordering() {
    assert_left_to_right(&single("abc \u{200f} def"), "abc \u{200f} def");
    assert_right_to_left(&single("\u{200f} Report"), "\u{200f} Report");
}

#[test]
fn lines_of_one_to_three_letters_reorder() {
    assert_right_to_left(&single("ש"), "ש");
    assert_right_to_left(&single("לש"), "של");
    assert_right_to_left(&single("ולש"), "שלו");
    assert_left_to_right(&single("%"), "%");
}

#[test]
fn a_left_to_right_override_inside_a_right_to_left_line_forces_its_letters_left_to_right() {
    assert_right_to_left(&single("אב \u{202d}גד\u{202c} הו"), "וה גד בא");
}

#[test]
fn a_right_to_left_override_inside_a_left_to_right_line_forces_its_letters_right_to_left() {
    assert_left_to_right(&single("abc \u{202e}de\u{202c} אב"), "abc בא ed");
}

#[test]
fn an_isolate_is_reordered_at_its_own_level_and_its_marks_are_dropped() {
    assert_right_to_left(&single("אב \u{2067}גד\u{2069} הו"), "וה דג בא");
    assert_left_to_right(&single("abc \u{2067}de\u{2069} אב"), "abc de בא");
    assert_left_to_right(&single("abc \u{2068}םולש\u{2069}"), "abc שלום");
}

#[test]
fn an_embedding_around_right_to_left_letters_is_reordered_without_its_marks() {
    assert_right_to_left(&single("\u{202b}םולש\u{202c} םלוע"), "עולם שלום");
    assert_left_to_right(&single("abc \u{202b}אב גד\u{202c} def"), "abc דג בא def");
}

#[test]
fn a_left_to_right_embedding_and_a_right_to_left_embedding_set_their_own_levels() {
    assert_left_to_right(&single("abc \u{202a}de\u{202c}אב"), "abc באde");
    assert_left_to_right(&single("abc \u{202b}de fg\u{202c} אב"), "abc בא de fg");
}

#[test]
fn a_first_strong_isolate_skips_the_isolates_nested_in_it() {
    assert_left_to_right(
        &single("abc \u{2068}\u{2066}x\u{2069}םולש\u{2069}"),
        "abc שלוםx",
    );
}

#[test]
fn a_closing_embedding_mark_inside_an_isolate_does_not_close_the_isolate() {
    assert_right_to_left(&single("אב \u{2067}ab\u{202c}גד\u{2069} הו"), "וה דגab בא");
}

fn small(visual: &str) -> Line {
    let mut found = lines(&sized_pdf(&[(72.0, 700.0, visual)], 2.0));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

#[test]
fn marks_beyond_the_depth_limit_are_counted_and_matched_with_their_closing_marks() {
    let embeddings = format!(
        "a {}אב גד{}הו{} c",
        "\u{202b}".repeat(70),
        "\u{202c}".repeat(7),
        "\u{202c}".repeat(63)
    );
    assert_left_to_right(&small(&embeddings), "a והדג בא c");
    let isolates = format!(
        "a {}אב גד{} c",
        "\u{2067}".repeat(70),
        "\u{2069}".repeat(70)
    );
    assert_left_to_right(&small(&isolates), "a דג בא c");
    let mixed = format!(
        "a {}אב{}גד{} c",
        "\u{2067}".repeat(70),
        "\u{202c}".repeat(3),
        "\u{2069}".repeat(70)
    );
    assert_left_to_right(&small(&mixed), "a דגבא c");
    let split = format!(
        "a {}אב{}גד{}הו c",
        "\u{2067}".repeat(70),
        "\u{2069}".repeat(7),
        "\u{2069}".repeat(63)
    );
    assert_left_to_right(&small(&split), "a דגבאוה c");
}

#[test]
fn the_direction_of_a_line_with_an_isolate_skips_the_isolated_text() {
    assert_eq!(
        single("\u{2067}םולש\u{2069} abc").direction,
        TextDirection::LeftToRight
    );
    assert_eq!(
        single("\u{2066}abc\u{2069} םולש").direction,
        TextDirection::RightToLeft
    );
}

#[test]
fn unmatched_closing_marks_change_nothing() {
    assert_right_to_left(&single("אב\u{202c}\u{2069} גד"), "דג בא");
}

#[test]
fn embeddings_nested_beyond_the_depth_limit_still_reorder() {
    let deep = format!("{}אב גד", "\u{202b}".repeat(200));
    assert_right_to_left(&single(&deep), "דג בא");
}

#[test]
fn a_line_of_65000_embedding_marks_is_reordered() {
    let line = format!("{}םולש", "\u{202b}".repeat(65_000));
    assert_eq!(single_long(&line), "שלום");
}

#[test]
fn a_line_of_only_direction_marks_is_not_reordered() {
    assert_eq!(single("\u{200f}\u{061c}").text, "\u{200f}\u{061c}");
    assert_eq!(single("abc \u{200f}\u{061c}").text, "abc \u{200f}\u{061c}");
}

fn single_long(visual: &str) -> String {
    let characters: Vec<char> = visual.chars().collect();
    let chunks: Vec<String> = characters
        .chunks(1_000)
        .map(|chunk| chunk.iter().collect())
        .collect();
    let placements: Vec<(f64, f64, &str)> = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| (72.0 + 6_000.0 * index as f64, 700.0, chunk.as_str()))
        .collect();
    let found = lines(&pdf(&placements));
    assert_eq!(found.len(), 1);
    found.into_iter().next().unwrap().text
}

#[test]
fn a_line_of_more_than_65536_characters_is_left_as_it_is() {
    let at_limit = "לש".repeat(32_768);
    assert_eq!(single_long(&at_limit), "של".repeat(32_768));
    let over_limit = format!("{at_limit}ל");
    assert_eq!(single_long(&over_limit), over_limit);
}

#[test]
fn a_combining_latin_letter_is_a_left_to_right_letter() {
    assert_left_to_right(&single("\u{36f}םולש"), "\u{36f}שלום");
}

#[test]
fn brackets_stored_as_logical_characters_in_reversed_positions_are_kept() {
    for (visual, logical) in [
        ("ףוס )םיירגוסב טסקט( הז", "זה (טקסט בסוגריים) סוף"),
        ("}ו{ ]ה[ ד )ג( ב )א(", "(א) ב (ג) ד [ה] {ו}"),
        (
            "]ג )ב( א[ טסקט )םלוע )םולש((",
            "((שלום) עולם) טקסט [א (ב) ג]",
        ),
        ("דועו )םלוע םולש(", "(שלום עולם) ועוד"),
        (")דועו( םלוע םולש", "שלום עולם (ועוד)"),
        ("›דועו‹ םלוע »םולש«", "«שלום» עולם ‹ועוד›"),
        ("ףוס >םלוע< םולש", "שלום <עולם> סוף"),
        (
            "ףוס ]abc 123[ םלוע )hello world( םולש",
            "שלום (hello world) עולם [abc 123] סוף",
        ),
        (")םולש(", "(שלום)"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn brackets_stored_as_mirrored_characters_are_swapped_back_in_every_shape() {
    for (visual, logical) in [
        ("ףוס (םיירגוסב טסקט) הז", "זה (טקסט בסוגריים) סוף"),
        ("{ו} [ה] ד (ג) ב (א)", "(א) ב (ג) ד [ה] {ו}"),
        (
            "[ג (ב) א] טסקט (םלוע (םולש))",
            "((שלום) עולם) טקסט [א (ב) ג]",
        ),
        ("דועו (םלוע םולש)", "(שלום עולם) ועוד"),
        ("(דועו) םלוע םולש", "שלום עולם (ועוד)"),
        ("‹דועו› םלוע «םולש»", "«שלום» עולם ‹ועוד›"),
        ("ףוס <םלוע> םולש", "שלום <עולם> סוף"),
        (
            "ףוס [abc 123] םלוע (hello world) םולש",
            "שלום (hello world) עולם [abc 123] סוף",
        ),
        ("(םולש)", "(שלום)"),
        ("ףוס םלוע ) םולש", "שלום ( עולם סוף"),
        ("םלוע םולש (1", "1) שלום עולם"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn brackets_around_and_beside_latin_text_keep_their_place_when_stored_as_logical_characters() {
    for (visual, logical) in [
        (
            "ךרע הריזחמ foo(bar) היצקנופה",
            "הפונקציה foo(bar) מחזירה ערך",
        ),
        ("בוט world )hello( םלוע", "עולם (hello) world טוב"),
        ("בוט םלוע )b()a( םולש", "שלום (a)(b) עולם טוב"),
        ("בוט םלוע world (test) םולש", "שלום world (test) עולם טוב"),
        ("םלוע )hello world( םולש", "שלום (hello world) עולם"),
        ("םלוע )b )a(( םולש", "שלום ((a) b) עולם"),
        ("בוט )םלוע( םולש", "שלום (עולם) טוב"),
        ("בוט )םלוע( )test( םולש", "שלום (test) (עולם) טוב"),
        ("םלוע }b{ ]a[ םולש", "שלום [a] {b} עולם"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn brackets_around_and_beside_latin_text_keep_their_place_when_stored_as_mirrored_characters() {
    for (visual, logical) in [
        (
            "ךרע הריזחמ foo(bar) היצקנופה",
            "הפונקציה foo(bar) מחזירה ערך",
        ),
        ("בוט םלוע (b)(a) םולש", "שלום (a)(b) עולם טוב"),
        ("בוט םלוע world (test) םולש", "שלום world (test) עולם טוב"),
        ("םלוע (hello world) םולש", "שלום (hello world) עולם"),
        ("בוט (םלוע) םולש", "שלום (עולם) טוב"),
        ("בוט (םלוע) (test) םולש", "שלום (test) (עולם) טוב"),
        ("םלוע {b} [a] םולש", "שלום [a] {b} עולם"),
    ] {
        assert_right_to_left(&single(visual), logical);
    }
}

#[test]
fn a_pair_after_a_latin_word_in_mirrored_storage_keeps_every_bracket_character() {
    for (visual, logical) in [
        ("בוט world (hello) םלוע", "עולם (hello) world טוב"),
        ("םלוע (b (a)) םולש", "שלום ((a) b) עולם"),
    ] {
        let mut found: Vec<char> = single(visual).text.chars().collect();
        let mut expected: Vec<char> = logical.chars().collect();
        found.sort_unstable();
        expected.sort_unstable();
        assert_eq!(found, expected);
    }
}

#[test]
fn a_pair_that_contains_a_pair_keeps_its_nest_when_stored_as_mirrored_characters() {
    assert_right_to_left(&single("םלוע (a (b)) םולש"), "שלום (a (b)) עולם");
}

#[test]
#[ignore = "the nest is split into two pairs when the outer pair is stored as logical characters in reversed positions"]
fn a_pair_that_contains_a_pair_keeps_its_nest_when_stored_as_logical_characters() {
    assert_right_to_left(&single("םלוע )a (b)( םולש"), "שלום (a (b)) עולם");
}

#[test]
#[ignore = "WeasyPrint 70 stores every bracket of this nest as a closing character"]
fn a_pair_that_contains_a_pair_keeps_its_nest_when_weasyprint_stores_it() {
    assert_right_to_left(&single("םלוע )a )b)) םולש"), "שלום (a (b)) עולם");
}

#[test]
fn an_empty_pair_after_a_latin_word_is_kept_when_weasyprint_stores_it() {
    assert_right_to_left(
        &single("םלוע xy a <> bar םלוע 3"),
        "3 עולם xy a <> bar עולם",
    );
}

fn nested_calls(depth: usize) -> (String, String) {
    let latin = format!("{}a{}", "f(".repeat(depth), ")".repeat(depth));
    (format!("םלוע {latin} םולש"), format!("שלום {latin} עולם"))
}

#[test]
fn bracket_pairs_nested_up_to_63_deep_are_resolved_and_deeper_ones_are_left_unpaired() {
    let (visual, logical) = nested_calls(63);
    assert_right_to_left(&single(&visual), &logical);
    let (visual, logical) = nested_calls(64);
    assert_ne!(single(&visual).text, logical);
}

#[test]
fn an_inner_pair_takes_the_direction_of_the_pair_around_it() {
    assert_eq!(single("ש x ((a) ש) ש").text, "ש (ש (a)) x ש");
}

#[test]
fn a_pair_with_no_text_before_it_in_a_left_to_right_line_stays_left_to_right() {
    assert_eq!(single("(א) ב abc").text, "(א) ב abc");
}

#[test]
fn a_pair_around_arabic_indic_digits_is_a_right_to_left_pair() {
    assert_eq!(
        single("ש (\u{661}\u{662}) abc").text,
        "(\u{661}\u{662}) ש abc"
    );
}

#[test]
fn an_outer_pair_is_resolved_before_the_pair_inside_it() {
    assert_eq!(single("א((א)אa)").text, "א((א)אa)");
}

#[test]
fn a_pair_around_nothing_takes_its_direction_from_the_neutrals_around_it() {
    assert_eq!(single("א()a").text, "א()a");
    assert_eq!(single("aא()").text, "aא()");
}

#[test]
fn a_pair_around_european_digits_is_a_right_to_left_pair() {
    assert_eq!(single("א(1)a").text, "(1)אa");
    assert_eq!(single("aא(1)").text, "a(1)א");
}

#[test]
fn a_line_with_one_right_to_left_letter_and_weak_characters_is_kept_as_written() {
    for line in ["3 א", "1. א", "ב.", "5 = א", "10: א", "- א", "(א) 3", "1א"] {
        assert_left_to_right(&single(line), line);
    }
}

#[test]
fn a_lone_right_to_left_letter_stays_right_to_left() {
    assert_right_to_left(&single("ש"), "ש");
    assert_right_to_left(&single(" ש "), " ש ");
}

#[test]
fn a_right_to_left_letter_that_leads_the_line_before_a_space_stays_right_to_left() {
    assert_eq!(single("א 1").direction, TextDirection::RightToLeft);
    assert_eq!(single("ש 1.").direction, TextDirection::RightToLeft);
}

fn aligned(visual: &str, right_edge: f64) -> Line {
    let x = right_edge - 6.0 * visual.chars().count() as f64;
    let mut found = lines(&pdf(&[(x, 700.0, visual)]));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

#[test]
fn a_right_aligned_line_ending_in_latin_text_is_right_to_left() {
    assert_right_to_left(&aligned("hello םלוע םולש", 540.0), "שלום עולם hello");
}

#[test]
fn the_same_line_aligned_left_stays_left_to_right() {
    assert_left_to_right(&single("hello םלוע םולש"), "hello שלום עולם");
}

#[test]
fn a_right_aligned_line_with_a_parenthesised_latin_term_keeps_the_term_in_place() {
    assert_right_to_left(&aligned("(test) םלוע םולש", 540.0), "שלום עולם (test)");
    assert_right_to_left(&aligned("םולש (test)", 540.0), "(test) שלום");
}

#[test]
fn a_left_aligned_line_with_a_parenthesised_latin_term_is_unchanged() {
    assert_left_to_right(&single("(test) םלוע םולש"), "(test) שלום עולם");
}

#[test]
fn a_right_aligned_latin_line_stays_left_to_right() {
    for line in ["hello world", "hello 123 (test)"] {
        assert_left_to_right(&aligned(line, 540.0), line);
    }
}

#[test]
fn a_right_aligned_single_letter_line_keeps_the_single_letter_decision() {
    assert_left_to_right(&aligned("3 א", 540.0), "3 א");
    assert_eq!(aligned("א 1", 540.0).direction, TextDirection::RightToLeft);
}

#[test]
fn centered_and_full_width_lines_fall_back_to_the_letters() {
    assert_left_to_right(&aligned("hello םלוע םולש", 306.0 + 42.0), "hello שלום עולם");
    let wide = "hello םלוע םולש hello םלוע םולש hello םלוע םולש hello םלוע םולש";
    let width = 6.0 * wide.chars().count() as f64;
    let found = lines(&pdf(&[((612.0 - width) / 2.0, 700.0, wide)]));
    assert_eq!(found[0].direction, TextDirection::LeftToRight);
}

#[test]
fn lines_sharing_a_right_edge_but_not_a_left_edge_are_right_aligned() {
    let first = "hello םלוע םולש";
    let second = "world ךלוע";
    fn place(text: &str) -> (f64, &str) {
        (540.0 - 6.0 * text.chars().count() as f64, text)
    }
    let (x1, t1) = place(first);
    let (x2, t2) = place(second);
    let found = lines(&pdf(&[(x1, 700.0, t1), (x2, 680.0, t2)]));
    assert_right_to_left(&found[0], "שלום עולם hello");
}

fn logical_stored(logical: &str) -> String {
    logical.chars().rev().collect()
}

fn mirrored_stored(logical: &str) -> String {
    logical
        .chars()
        .rev()
        .map(|character| match character {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            other => other,
        })
        .collect()
}

fn page_texts(visual: &[String]) -> Vec<String> {
    let placements: Vec<(f64, f64, &str)> = visual
        .iter()
        .enumerate()
        .map(|(row, text)| (72.0, 700.0 - 20.0 * row as f64, text.as_str()))
        .collect();
    lines(&pdf(&placements))
        .into_iter()
        .map(|line| line.text)
        .collect()
}

#[test]
fn a_page_storing_logical_brackets_keeps_a_list_marker_bracket() {
    let visual = [logical_stored("שלום (עולם) טוב"), "םולש )1".to_string()];
    assert_eq!(page_texts(&visual), ["שלום (עולם) טוב", "1) שלום"]);
}

#[test]
fn a_page_storing_mirrored_brackets_swaps_a_list_marker_bracket() {
    let visual = [mirrored_stored("שלום (עולם) טוב"), "םולש (1".to_string()];
    assert_eq!(page_texts(&visual), ["שלום (עולם) טוב", "1) שלום"]);
}

#[test]
fn a_page_storing_logical_brackets_keeps_a_wrapped_pair() {
    let first = "זה טקסט ארוך (שמתחיל כאן";
    let second = "וממשיך בשורה הבאה) וגומר";
    let visual = [logical_stored(first), logical_stored(second)];
    assert_eq!(page_texts(&visual), [first, second]);
}

#[test]
fn a_page_storing_mirrored_brackets_swaps_a_wrapped_pair() {
    let first = "זה טקסט ארוך (שמתחיל כאן";
    let second = "וממשיך בשורה הבאה) וגומר";
    let visual = [mirrored_stored(first), mirrored_stored(second)];
    assert_eq!(page_texts(&visual), [first, second]);
}

#[test]
fn a_page_without_bracket_evidence_swaps_a_lone_bracket() {
    assert_eq!(page_texts(&["םולש )1".to_string()]), ["1( שלום"]);
    assert_eq!(page_texts(&["םלוע ( םולש".to_string()]), ["שלום ) עולם"]);
}
