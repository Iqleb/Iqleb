use std::path::{Path, PathBuf};

use super::fonts::face_for;
use super::shape::Cell;
use super::*;
use crate::image_pdf::{PdfPageSize, MAX_PDF_MARGIN_MM};

fn values(dir: &Path, text: &str) -> PathBuf {
    let path = dir.join("values.csv");
    std::fs::write(&path, text).unwrap();
    path
}

type Rendered = (usize, Vec<u8>, Vec<Note>);

fn render_on(text: &str, page: PdfPageOptions, limits: &Limits) -> Result<Rendered, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = values(dir.path(), text);
    let sections = [Section {
        heading: None,
        values: &input,
        right_to_left: false,
    }];
    let pdf = write(
        &sections,
        &dir.path().join("out.pdf"),
        page,
        &ConversionCancellation::new(),
        limits,
        &mut |_| {},
    )?;
    let bytes = std::fs::read(pdf.temp.path()).unwrap();
    Ok((pdf.pages, bytes, pdf.notes))
}

fn render(text: &str, limits: &Limits) -> Result<Rendered, IqlebError> {
    render_on(text, PdfPageOptions::default(), limits)
}

fn first_note(text: &str) -> String {
    render(text, &LIMITS).unwrap().2.remove(0).text
}

fn refusal(text: &str, limits: &Limits) -> String {
    render(text, limits).unwrap_err().to_string()
}

fn rows(count: usize) -> String {
    (0..count).map(|row| format!("{row}\n")).collect()
}

#[test]
fn text_at_the_byte_ceiling_is_laid_out_and_one_byte_more_is_refused() {
    let text = "a,b\n1,2\n";
    let at = Limits {
        text_bytes: text.len() as u64,
        ..LIMITS
    };
    assert!(render(text, &at).is_ok());
    let below = Limits {
        text_bytes: text.len() as u64 - 1,
        ..LIMITS
    };
    assert!(refusal(text, &below).contains("of text, the most Iqleb lays out in one PDF"));
}

#[test]
fn a_cell_at_the_character_ceiling_is_laid_out_and_one_more_is_refused() {
    let at = Limits {
        cell_chars: 3,
        ..LIMITS
    };
    assert!(render("h\nabc\n", &at).is_ok());
    let error = refusal("h,i\nx,abcd\n", &at);
    assert!(
        error.contains("the cell in row 2, column 2 holds more than 3 characters"),
        "{error}"
    );
}

#[test]
fn shaped_glyphs_at_the_ceiling_are_laid_out_and_one_more_is_refused() {
    let at = Limits {
        glyphs: 3,
        ..LIMITS
    };
    assert!(render("abc\n", &at).is_ok());
    assert!(refusal("abcd\n", &at).contains("shape to more than 3 glyphs"));
}

#[test]
fn a_table_at_the_page_ceiling_is_written_and_one_page_more_is_refused() {
    let text = rows(60);
    let (pages, ..) = render(&text, &LIMITS).unwrap();
    assert_eq!(pages, 2);
    let at = Limits { pages: 2, ..LIMITS };
    assert_eq!(render(&text, &at).unwrap().0, 2);
    let below = Limits { pages: 1, ..LIMITS };
    assert!(refusal(&text, &below).contains("more than 1 pages"));
}

#[test]
fn the_tallest_row_that_fits_a_page_is_kept_and_one_line_more_is_refused() {
    let cell = |lines: usize| format!("h\n\"{}\"\n", vec!["x"; lines].join("\n"));
    assert!(render(&cell(63), &LIMITS).is_ok());
    assert!(refusal(&cell(64), &LIMITS).contains("row 2 is taller than a page"));
}

#[test]
fn repeated_runs_write_identical_bytes() {
    let text = "name,city\nAlice,Paris\nمحمد,القاهرة\nשלום,ירושלים\n";
    assert_eq!(
        render(text, &LIMITS).unwrap().1,
        render(text, &LIMITS).unwrap().1
    );
}

#[test]
fn a_header_only_table_and_an_empty_table_each_make_one_page() {
    assert_eq!(render("a,b\n", &LIMITS).unwrap().0, 1);
    assert_eq!(render("", &LIMITS).unwrap().0, 1);
}

#[test]
fn faces_follow_the_fallback_chain_and_neutrals_stay_with_their_run() {
    assert_eq!(face_for('a', None), 0);
    assert_eq!(face_for('ب', None), 1);
    assert_eq!(face_for('ש', None), 2);
    assert_eq!(face_for('1', Some(1)), 1);
    assert_eq!(face_for(' ', Some(2)), 2);
    assert_eq!(face_for('a', Some(1)), 0);
}

#[test]
fn wrapped_lines_cover_the_text_and_stay_within_the_width() {
    let text = "alpha beta gamma delta epsilon zeta eta theta";
    let cell = Cell::new(text);
    let lines = cell.lines(12_000.0, &mut 0);
    assert!(lines.len() > 1);
    let shown: Vec<&str> = lines.iter().map(|line| &text[line.shown.clone()]).collect();
    assert_eq!(shown.join(" "), text);
    assert!(lines.iter().all(|line| line.width <= 12_000.5));
}

#[test]
fn a_word_wider_than_the_column_breaks_between_graphemes() {
    let text = "e\u{301}".repeat(40);
    let cell = Cell::new(&text);
    let lines = cell.lines(1_000.0, &mut 0);
    assert!(lines.len() > 1);
    for line in &lines {
        assert!(text[line.shown.clone()].starts_with('e'));
        assert!(text[line.shown.clone()].ends_with('\u{301}'));
    }
    let joined: String = lines.iter().map(|line| &text[line.shown.clone()]).collect();
    assert_eq!(joined, text);
}

#[test]
fn a_right_to_left_paragraph_is_marked_and_its_glyphs_carry_their_text() {
    let text = "مرحبا بالعالم";
    let cell = Cell::new(text);
    let lines = cell.lines(f32::INFINITY, &mut 0);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].rtl);
    let (glyphs, _) = cell.render(&lines[0]);
    let mut carried: Vec<(usize, &str)> = glyphs
        .iter()
        .filter_map(|glyph| glyph.text.clone().map(|range| (range.start, &text[range])))
        .collect();
    carried.sort();
    let joined: String = carried.into_iter().map(|(_, piece)| piece).collect();
    assert_eq!(joined, text);
}

#[test]
fn the_page_size_turns_landscape_only_for_a_table_wider_than_portrait() {
    let narrow = "a,b\n1,2\n";
    let wide: String = (0..12)
        .map(|column| format!("column number {column}"))
        .collect::<Vec<_>>()
        .join(",")
        + "\n";
    let default = PdfPageOptions::default();
    let letter = PdfPageOptions::new(PdfPageSize::Letter, MAX_PDF_MARGIN_MM).unwrap();
    for (text, page, media) in [
        (narrow, default, "/MediaBox [0 0 595.2756 841.8898]"),
        (wide.as_str(), default, "/MediaBox [0 0 841.8898 595.2756]"),
        (narrow, letter, "/MediaBox [0 0 612 792]"),
    ] {
        let bytes = render_on(text, page, &LIMITS).unwrap().1;
        assert!(
            bytes
                .windows(media.len())
                .any(|window| window == media.as_bytes()),
            "{media}"
        );
    }
}

#[test]
fn a_cancelled_conversion_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = values(dir.path(), "a\n1\n");
    let output = dir.path().join("out.pdf");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let sections = [Section {
        heading: None,
        values: &input,
        right_to_left: false,
    }];
    assert!(write(
        &sections,
        &output,
        PdfPageOptions::default(),
        &cancellation,
        &LIMITS,
        &mut |_| {},
    )
    .is_err());
    assert!(!output.exists());
}

#[test]
fn a_table_exactly_as_wide_as_a_portrait_page_stays_portrait() {
    let page = (600.0, 800.0);
    assert_eq!(layout::orientation(580.0, page, 10.0), (600.0, 800.0));
    assert_eq!(layout::orientation(580.5, page, 10.0), (800.0, 600.0));
    assert_eq!(layout::orientation(600.0, page, 0.0), (600.0, 800.0));
}

#[test]
fn columns_that_exactly_fill_the_room_share_one_band() {
    assert_eq!(layout::bands(&[100.0, 100.0, 50.0], 200.0), [0..2, 2..3]);
    assert_eq!(layout::bands(&[100.0, 100.0, 50.0], 250.0), [0..3; 1]);
    assert_eq!(layout::bands(&[100.0, 100.0, 50.0], 249.5), [0..2, 2..3]);
}

#[test]
fn rows_that_exactly_fill_a_page_stay_on_it_and_one_more_starts_the_next() {
    assert_eq!(
        layout::paginate(20.0, &[40.0, 40.0], 100.0, true),
        Ok(vec![1..3; 1])
    );
    assert_eq!(
        layout::paginate(20.0, &[40.0, 40.0, 1.0], 100.0, true),
        Ok(vec![1..3, 3..4])
    );
    assert_eq!(
        layout::paginate(20.0, &[80.0], 100.0, true),
        Ok(vec![1..2; 1])
    );
    assert_eq!(layout::paginate(20.0, &[80.5], 100.0, true), Err(1));
    assert_eq!(layout::paginate(100.0, &[], 100.0, true), Ok(vec![1..1; 1]));
    assert_eq!(layout::paginate(100.5, &[], 100.0, true), Err(0));
}

#[test]
fn without_a_repeated_header_later_pages_give_its_room_to_rows() {
    let heights = [40.0, 40.0, 30.0, 30.0, 30.0, 30.0];
    assert_eq!(
        layout::paginate(20.0, &heights, 100.0, false),
        Ok(vec![1..3, 3..6, 6..7])
    );
    assert_eq!(
        layout::paginate(20.0, &heights, 100.0, true),
        Ok(vec![1..3, 3..5, 5..7])
    );
    assert_eq!(
        layout::paginate(20.0, &[100.0], 100.0, false),
        Ok(vec![1..1, 1..2])
    );
    assert_eq!(layout::paginate(20.0, &[100.5], 100.0, false), Err(1));
}

#[test]
fn a_header_taller_than_a_page_is_refused_as_row_one() {
    let header = format!("\"{}\"\n1\n", vec!["x"; 65].join("\n"));
    assert!(refusal(&header, &LIMITS).contains("row 1 is taller than a page"));
}

#[test]
fn a_margin_takes_room_from_both_the_width_and_the_height() {
    let wide: String = (0..9)
        .map(|column| format!("column number {column}"))
        .collect::<Vec<_>>()
        .join(",")
        + "\n";
    let text = wide + &rows(60);
    let pages = |margin| {
        let options = PdfPageOptions::new(PdfPageSize::A4, margin).unwrap();
        render_on(&text, options, &LIMITS).unwrap().0
    };
    assert_eq!(pages(0), 2);
    assert_eq!(pages(MAX_PDF_MARGIN_MM), 8);
}

#[test]
fn the_missing_glyph_note_counts_in_the_singular_and_lists_at_most_twenty() {
    let one = missing_note(Missing {
        count: 1,
        outside_cjk: 1,
        first: vec![('\u{E000}', 3)],
    })
    .unwrap();
    assert_eq!(
        one.text,
        "1 character has no glyph in the bundled fonts and prints as a box: U+E000 on page 3."
    );
    let listed = |count: u64| {
        missing_note(Missing {
            count,
            outside_cjk: count,
            first: vec![('\u{E000}', 1); 20],
        })
        .unwrap()
        .text
    };
    assert!(listed(20).starts_with("20 characters have no glyph"));
    assert!(listed(20).contains("print as a box: U+E000"));
    assert!(listed(21).contains("as a box; the first 20 are: U+E000"));
    assert!(missing_note(Missing::default()).is_none());
}

#[test]
fn the_missing_glyph_note_names_the_bundled_fonts_only_when_all_missing_characters_are_cjk() {
    let cjk = first_note("h\n\u{4E2D}\u{3042}\u{D55C}\n");
    assert!(
        cjk.contains("Chinese, Japanese and Korean are not included in the bundled fonts"),
        "{cjk}"
    );
    let mixed = first_note("h\n\u{4E2D}\u{E000}\n");
    assert!(!mixed.contains("Chinese, Japanese and Korean"), "{mixed}");
    assert!(mixed.contains("no glyph in the bundled fonts"), "{mixed}");
}

#[test]
fn the_page_listing_keeps_the_first_twenty_missing_characters() {
    for (count, listed) in [(20, 20), (21, 20)] {
        let text = format!("h\n{}\n", "\u{E000}".repeat(count));
        let note = first_note(&text);
        assert_eq!(note.matches("on page 1").count(), listed, "{note}");
        assert!(note.starts_with(&format!("{count} characters")), "{note}");
    }
}

#[test]
fn a_cancellation_after_the_last_page_stops_before_the_fonts_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = values(dir.path(), "a\n1\n");
    let output = dir.path().join("out.pdf");
    let table = values::read(&input, &output, &LIMITS, &mut 0).unwrap();
    let plan = layout::plan(
        &table,
        PdfPageOptions::default(),
        &Section {
            heading: None,
            values: &input,
            right_to_left: false,
        },
        &output,
        &ConversionCancellation::new(),
        &LIMITS,
        &mut layout::Spent::default(),
    )
    .unwrap();
    let mut emitter = emit::Emitter::new(Vec::new()).unwrap();
    emitter.page(&table, &plan, &plan.pages[0]).unwrap();
    let error = emitter.finish(&|| true).err().unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
}

#[test]
fn a_short_record_is_padded_with_empty_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = values(dir.path(), "a,b\n1\n");
    let table = values::read(&input, &dir.path().join("out.pdf"), &LIMITS, &mut 0).unwrap();
    assert_eq!((table.rows(), table.columns()), (2, 2));
    assert_eq!(table.cell(1, 0), "1");
    assert_eq!(table.cell(1, 1), "");
}

#[test]
fn a_column_narrower_than_one_letter_puts_each_letter_on_its_own_line() {
    let text = "ab cd";
    let cell = Cell::new(text);
    let shown: Vec<&str> = cell
        .lines(10.0, &mut 0)
        .iter()
        .map(|line| &text[line.shown.clone()])
        .collect();
    assert_eq!(shown, ["a", "b", "c", "d"]);
}

#[test]
fn a_line_exactly_as_wide_as_the_slack_allows_is_not_broken() {
    let text = "ab cd";
    let cell = Cell::new(text);
    let width = cell.lines(f32::INFINITY, &mut 0)[0].width;
    assert_eq!(cell.lines(width - shape::FIT_SLACK, &mut 0).len(), 1);
    assert_eq!(cell.lines(width - shape::FIT_SLACK - 1.0, &mut 0).len(), 2);
}

#[test]
fn an_empty_paragraph_keeps_its_own_line_with_nothing_drawn() {
    let text = "a\n\nb";
    let cell = Cell::new(text);
    let lines = cell.lines(f32::INFINITY, &mut 0);
    assert_eq!(lines.len(), 3);
    assert!(lines[1].shown.is_empty());
    assert!(cell.render(&lines[1]).0.is_empty());
    assert_eq!(cell.render(&lines[2]).0.len(), 1);
}

#[test]
fn a_glyph_without_contours_draws_no_path_and_a_letter_draws_a_closed_fill() {
    let mut paths = String::new();
    emit::outline(&mut paths, 0, 3, (0.0, 0.0));
    assert!(paths.is_empty());
    emit::outline(&mut paths, 0, 82, (10.0, 20.0));
    assert!(paths.contains(" m\n"), "{paths}");
    assert!(paths.ends_with("h\nf\n"), "{paths}");
}

#[test]
fn a_word_broken_between_letters_keeps_a_prefix_exactly_as_wide_as_the_slack_allows() {
    let five = Cell::new("xxxxx").lines(f32::INFINITY, &mut 0)[0].width;
    let text = "x".repeat(10);
    let cell = Cell::new(&text);
    let lines = cell.lines(five - shape::FIT_SLACK, &mut 0);
    assert_eq!(text[lines[0].shown.clone()].len(), 5);
}

#[test]
fn a_cell_of_spaces_keeps_one_empty_line_with_nothing_drawn() {
    let cell = Cell::new("   ");
    let lines = cell.lines(f32::INFINITY, &mut 0);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].shown.is_empty());
    assert!(cell.render(&lines[0]).0.is_empty());
}
