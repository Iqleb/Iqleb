use super::*;

impl<'a> MarkdownWriter<'a> {
    pub(super) fn write_runs(
        &mut self,
        runs: &[Run],
        location: &str,
        in_table: bool,
        in_heading: bool,
    ) -> String {
        let mut output = String::new();
        let mut merged = merge_adjacent_runs(runs);
        drop_line_feed_after_split_carriage_return(&mut merged);
        if !in_table && trim_trailing_line_breaks(&mut merged) {
            self.warn_location(
                location.into(),
                "trailing line break",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "A line break that ends a paragraph or heading has no Markdown representation and was dropped.",
                MarkdownReason::TrailingLineBreak,
            );
        }
        let mut before: Option<char> = None;
        let mut group: Option<EmphasisGroup> = None;
        let mut stretch_end = 0;
        let mut segments: Vec<(Option<(bool, bool)>, bool)> = Vec::new();
        for (index, run) in merged.iter().enumerate() {
            if run.style.name.as_deref().is_some_and(|name| name != "code") {
                self.warn_location(
                    location.into(),
                    "run named style",
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    "Only the adapter's `code` run style has a Markdown representation.",
                    MarkdownReason::RunStyle,
                );
            }
            if run.style.underline
                || run.style.font_family.is_some()
                || run.style.font_size_half_points.is_some()
                || run.style.color.is_some()
            {
                self.warn_location(
                    location.into(),
                    "unsupported run formatting",
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    "Markdown output retains text, emphasis, strong text, code spans, and links but omits other run formatting.",
                    MarkdownReason::RunFormatting,
                );
            }
            let inferred_direction = first_strong_direction(&run.text);
            if run.style.direction
                != (inferred_direction == TextDirection::RightToLeft)
                    .then_some(TextDirection::RightToLeft)
            {
                self.warn_location(
                    location.into(),
                    "explicit run direction",
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    "Markdown preserves Unicode text but cannot encode an explicit run-direction override.",
                    MarkdownReason::RunDirection,
                );
            }

            let is_code = run.style.name.as_deref() == Some("code");
            let normalized_line_endings;
            let run_text = if run.text.contains(['\r', '\n']) {
                if is_code {
                    self.warn_location(
                        location.into(),
                        "code-span line ending",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "CommonMark code spans normalize line endings to spaces.",
                        MarkdownReason::CodeSpanLineEnding,
                    );
                } else if in_table {
                    self.warn_location(
                        location.into(),
                        "table-cell line break",
                        DiagnosticAction::Normalized,
                        FidelityImpact::PartialContent,
                        "GFM tables have no portable multiline-cell syntax; line endings are retained as spaces.",
                        MarkdownReason::TableCellLineBreak,
                    );
                } else if in_heading {
                    self.warn_location(
                        location.into(),
                        "heading line break",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "ATX headings cannot span lines; line endings are retained as spaces.",
                        MarkdownReason::HeadingLineBreak,
                    );
                } else if !self.plain_text_source {
                    self.warn_location(
                        location.into(),
                        "hard line break",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "Canonical line endings are emitted as CommonMark hard breaks.",
                        MarkdownReason::HardBreakWritten,
                    );
                }
                normalized_line_endings =
                    normalize_line_endings(&run.text, is_code || in_table || in_heading);
                normalized_line_endings.as_str()
            } else {
                run.text.as_str()
            };
            if is_code && run_text.is_empty() {
                self.warn_location(
                    location.into(),
                    "empty code span",
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    "CommonMark has no distinct empty code-span node.",
                    MarkdownReason::EmptyCodeSpan,
                );
            }
            let styled = run.style.bold || run.style.italic || run.style.strikethrough;
            let linked = run
                .link
                .as_ref()
                .is_some_and(|link| safe_link_target(&link.target));
            if group.is_none() && index >= stretch_end {
                let (end, has_code) = emphasis_stretch(&merged, index);
                stretch_end = end.max(index + 1);
                if has_code {
                    group = Some(EmphasisGroup::new(index, end, run, before));
                }
            }
            let (segment_start, segment_flags, completes) =
                group
                    .as_ref()
                    .map_or((index, plain_emphasis(run), true), |open| {
                        (
                            open.start,
                            Some((open.bold, open.italic)),
                            index + 1 == open.end,
                        )
                    });
            let mut text = if let Some(open) = group.as_mut() {
                let last = index + 1 == open.end;
                let next = if last {
                    merged[index + 1..].iter().find_map(first_emitted_char)
                } else {
                    None
                };
                let (whitespace, punctuation) =
                    open.push(run_text, is_code, in_table, last, next, before);
                self.warn_boundary(location, whitespace, punctuation);
                if last {
                    group.take().map(EmphasisGroup::finish).unwrap_or_default()
                } else {
                    String::new()
                }
            } else if styled && !is_code {
                let (leading, core, trailing) = split_boundary_whitespace(run_text);
                let (before_edge, after_edge) = if linked {
                    (Some('['), Some(']'))
                } else {
                    (
                        leading.chars().next_back().or(before),
                        trailing
                            .chars()
                            .next()
                            .or_else(|| merged[index + 1..].iter().find_map(first_emitted_char)),
                    )
                };
                let (head, core, tail) = peel_boundary_punctuation(core, before_edge, after_edge);
                self.warn_boundary(
                    location,
                    !leading.is_empty() || !trailing.is_empty(),
                    !head.is_empty() || !tail.is_empty(),
                );
                let core = apply_emphasis(
                    escape_text(core, in_table),
                    run.style.bold,
                    run.style.italic,
                    run.style.strikethrough,
                );
                format!(
                    "{}{}{}{}{}",
                    escape_text(leading, in_table),
                    escape_text(head, in_table),
                    core,
                    escape_text(tail, in_table),
                    escape_text(trailing, in_table)
                )
            } else {
                let text = if is_code {
                    code_span(run_text, in_table)
                } else {
                    escape_text(run_text, in_table)
                };
                apply_emphasis(
                    text,
                    run.style.bold,
                    run.style.italic,
                    run.style.strikethrough,
                )
            };

            if let Some(link) = &run.link {
                if safe_link_target(&link.target) {
                    text = markdown_link(&text, link, in_table);
                } else {
                    self.warn_location(
                        location.into(),
                        "unsafe hyperlink target",
                        DiagnosticAction::Omitted,
                        FidelityImpact::PartialContent,
                        "Only inert http, https, and simple mailto links are serialized; local link text remains.",
                        MarkdownReason::LinkUnsafeDropped,
                    );
                }
            }
            if completes {
                let touches = segment_start > 0
                    && touching(&merged[segment_start - 1], &merged[segment_start]);
                segments.push((segment_flags, touches));
                let adjacent_strike = touches
                    && merged[segment_start].style.strikethrough
                    && merged[segment_start - 1].style.strikethrough;
                if adjacent_strike
                    || needs_emphasis_separator(&segments[segments.len().saturating_sub(3)..])
                {
                    output.push_str(EMPTY_HTML_COMMENT);
                }
            }
            output.push_str(&text);
            if linked {
                before = Some(')');
            } else if is_code && !run_text.is_empty() {
                before = Some('`');
            } else if let Some(last) = run_text.chars().next_back() {
                before = Some(last);
            }
        }
        output
    }

    fn warn_boundary(&mut self, location: &str, whitespace: bool, punctuation: bool) {
        if whitespace {
            self.warn_location(
                location.into(),
                "styled boundary whitespace",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "CommonMark emphasis delimiters cannot include boundary whitespace; visible whitespace is retained outside the style.",
                MarkdownReason::BoundaryWhitespace,
            );
        }
        if punctuation {
            self.warn_location(
                location.into(),
                "styled boundary punctuation",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "CommonMark emphasis delimiters next to a letter, digit, or CJK character cannot enclose boundary punctuation; the punctuation is retained outside the style.",
                MarkdownReason::BoundaryPunctuation,
            );
        }
    }
}
