use super::*;

fn seeded_text(alphabet: &[&str], count: usize) -> String {
    let mut seed = 11u64;
    (0..count)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            alphabet[(seed >> 33) as usize % alphabet.len()]
        })
        .collect()
}

fn block(text: String) -> Block {
    Block {
        spans: vec![(0..text.len(), 0)],
        text,
        styles: vec![Style {
            chain: vec![0],
            size: 12.0,
            color: RgbColor {
                red: 0,
                green: 0,
                blue: 0,
            },
            underline: false,
            strikethrough: false,
            link: None,
            rise: 0.0,
        }],
        rtl: false,
        tabs: Tabs::default(),
    }
}

fn layout_steps(text: String) -> usize {
    STEPS.with(|steps| steps.set(0));
    let mut glyphs = 0;
    lay_out(&block(text), |_| 30.0, 1.0, &mut glyphs, u64::MAX).expect("within the glyph limit");
    STEPS.with(|steps| steps.get())
}

#[test]
fn layout_work_grows_linearly() {
    for alphabet in [
        &["a", "b", " ", "\n"][..],
        &["a", "b", "\u{5d0}", "7", " "],
        &["\n"],
    ] {
        let run = |count: usize| layout_steps(seeded_text(alphabet, count));
        let (small, large) = (run(400), run(3_200));
        assert!(
            large <= 9 * small + 100,
            "{alphabet:?}: {small} then {large} steps"
        );
    }
}

#[test]
fn the_runs_of_a_line_match_those_of_the_whole_text() {
    let alphabet = [
        "a", " ", "\u{5d0}", "\u{627}", "7", "(", ")", "\t", "\u{e9}", "\n", "\u{202b}",
        "\u{202c}", "\u{200b}", "\u{2067}", "\u{2069}",
    ];
    let block = block(seeded_text(&alphabet, 60));
    for level in [Level::ltr(), Level::rtl()] {
        let layout = Layout {
            block: &block,
            bidi: BidiInfo::new(&block.text, Some(level)),
        };
        let ends: Vec<usize> = block.text.char_indices().map(|(at, _)| at).collect();
        for paragraph in &layout.bidi.paragraphs {
            let inside = |at: &&usize| paragraph.range.contains(at);
            for &start in ends.iter().filter(inside) {
                for &end in ends.iter().filter(inside).filter(|&&end| end > start) {
                    let (levels, runs) = layout.bidi.visual_runs(paragraph, start..end);
                    let (line_levels, line_runs) = layout.line_runs(paragraph, &(start..end));
                    assert_eq!(line_levels, levels[start..end]);
                    let shifted: Vec<Range<usize>> = line_runs
                        .into_iter()
                        .map(|run| start + run.start..start + run.end)
                        .collect();
                    assert_eq!(shifted, runs);
                }
            }
        }
    }
}

#[test]
fn visible_ends_match_the_trimmed_text() {
    let text = seeded_text(&["a", " ", "\u{2003}", "\u{e9}", "\t"], 400);
    let ends = visible_ends(&text);
    assert_eq!(ends.len(), text.len() + 1);
    for at in (0..=text.len()).filter(|&at| text.is_char_boundary(at)) {
        assert_eq!(ends[at], text[..at].trim_end().len(), "{at}");
    }
}

fn link_allocations(words: usize) -> usize {
    let mut linked = block("word ".repeat(words));
    linked.styles[0].link = Some("https://example.org/a".into());
    let mut glyphs = 0;
    let laid = lay_out(&linked, |_| 30.0, 1.0, &mut glyphs, u64::MAX).expect("within the limit");
    let held: std::collections::BTreeSet<*const u8> = laid
        .lines
        .iter()
        .flat_map(|line| &line.items)
        .map(|placed| placed.link.as_ref().expect("a linked item").as_ptr())
        .collect();
    held.len()
}

#[test]
fn a_link_target_is_held_once_for_all_its_lines() {
    assert_eq!((link_allocations(100), link_allocations(800)), (1, 1));
}
