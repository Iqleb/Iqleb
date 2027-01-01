use super::*;

pub(super) fn apply_emphasis(text: String, bold: bool, italic: bool, strike: bool) -> String {
    if text.is_empty() {
        return text;
    }
    let text = match (bold, italic) {
        (true, true) => format!("***{text}***"),
        (true, false) => format!("**{text}**"),
        (false, true) => format!("*{text}*"),
        (false, false) => text,
    };
    if strike {
        format!("~~{text}~~")
    } else {
        text
    }
}

pub(super) struct EmphasisGroup {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) strike: bool,
    before: Option<char>,
    next: Option<char>,
    lead: String,
    inner: String,
    trail: String,
}

impl EmphasisGroup {
    pub(super) fn new(start: usize, end: usize, first: &Run, before: Option<char>) -> Self {
        Self {
            start,
            end,
            bold: first.style.bold,
            italic: first.style.italic,
            strike: first.style.strikethrough,
            before,
            next: None,
            lead: String::new(),
            inner: String::new(),
            trail: String::new(),
        }
    }

    pub(super) fn push(
        &mut self,
        run_text: &str,
        is_code: bool,
        in_table: bool,
        last: bool,
        next: Option<char>,
        before: Option<char>,
    ) -> (bool, bool) {
        self.next = next;
        if is_code {
            self.inner.push_str(&code_span(run_text, in_table));
            return (false, false);
        }
        let first = self.inner.is_empty();
        let body = if first {
            run_text.trim_start()
        } else {
            run_text
        };
        let lead_whitespace = &run_text[..run_text.len() - body.len()];
        let trimmed = if last { body.trim_end() } else { body };
        let trail_whitespace = &body[trimmed.len()..];
        let (head, _, tail) = peel_boundary_punctuation(
            trimmed,
            lead_whitespace
                .chars()
                .next_back()
                .or_else(|| self.lead.chars().next_back())
                .or(before),
            trail_whitespace.chars().next().or(next),
        );
        let head = if first { head } else { "" };
        let tail = if last { tail } else { "" };
        self.lead.push_str(&escape_text(lead_whitespace, in_table));
        self.lead.push_str(&escape_text(head, in_table));
        self.inner.push_str(&escape_text(
            &trimmed[head.len()..trimmed.len() - tail.len()],
            in_table,
        ));
        self.trail = format!(
            "{}{}",
            escape_text(tail, in_table),
            escape_text(trail_whitespace, in_table)
        );
        (
            !lead_whitespace.is_empty() || !trail_whitespace.is_empty(),
            !head.is_empty() || !tail.is_empty(),
        )
    }

    pub(super) fn finish(self) -> String {
        if self.inner.is_empty() {
            return self.lead + &self.trail;
        }
        let opening_gap = self.inner.starts_with('`')
            && blocks_flanking(self.lead.chars().next_back().or(self.before));
        let closing_gap =
            self.inner.ends_with('`') && blocks_flanking(self.trail.chars().next().or(self.next));
        format!(
            "{}{}{}{}{}",
            self.lead,
            if opening_gap { EMPTY_HTML_COMMENT } else { "" },
            apply_emphasis(self.inner, self.bold, self.italic, self.strike),
            if closing_gap { EMPTY_HTML_COMMENT } else { "" },
            self.trail
        )
    }
}

pub(super) fn emphasis_stretch(runs: &[Run], start: usize) -> (usize, bool) {
    let flags = (
        runs[start].style.bold,
        runs[start].style.italic,
        runs[start].style.strikethrough,
    );
    let end = start
        + runs[start..]
            .iter()
            .take_while(|run| {
                run.link.is_none()
                    && (run.style.bold, run.style.italic, run.style.strikethrough) == flags
            })
            .count();
    let has_code = flags != (false, false, false)
        && runs[start..end]
            .iter()
            .any(|run| run.style.name.as_deref() == Some("code"));
    (end, has_code)
}

pub(super) fn blocks_flanking(neighbour: Option<char>) -> bool {
    neighbour.is_some_and(|character| {
        !character.is_whitespace() && !is_commonmark_punctuation(character)
    })
}

pub(super) fn plain_emphasis(run: &Run) -> Option<(bool, bool)> {
    let plain = run.style.name.as_deref().is_none_or(|name| name == "code")
        && run.link.is_none()
        && !run.text.is_empty();
    (plain && (run.style.bold || run.style.italic)).then_some((run.style.bold, run.style.italic))
}

pub(super) fn touching(left: &Run, right: &Run) -> bool {
    last_emitted_char(left).is_some_and(|c| !c.is_whitespace())
        && first_emitted_char(right).is_some_and(|c| !c.is_whitespace())
}

pub(super) fn needs_emphasis_separator(segments: &[(Option<(bool, bool)>, bool)]) -> bool {
    matches!(
        segments,
        [
            (Some((true, false)), _),
            (Some((true, true)), true),
            (Some((false, true)), true)
        ] | [
            (Some((false, true)), _),
            (Some((true, true)), true),
            (Some((true, false)), true)
        ]
    )
}

pub(super) fn last_emitted_char(run: &Run) -> Option<char> {
    if run.style.name.as_deref() == Some("code") && !run.text.is_empty() {
        Some('`')
    } else {
        run.text.chars().next_back()
    }
}

pub(super) fn first_emitted_char(run: &Run) -> Option<char> {
    if run
        .link
        .as_ref()
        .is_some_and(|link| safe_link_target(&link.target))
    {
        Some('[')
    } else if run.style.name.as_deref() == Some("code") && !run.text.is_empty() {
        Some('`')
    } else {
        run.text.chars().next()
    }
}

pub(super) fn is_commonmark_punctuation(character: char) -> bool {
    character.is_ascii_punctuation()
        || matches!(
            character as u32,
            0xa1..=0xa9
                | 0xab
                | 0xac
                | 0xae..=0xb1
                | 0xb4
                | 0xb6..=0xb8
                | 0xbb
                | 0xbf
                | 0xd7
                | 0xf7
                | 0x37e
                | 0x387
                | 0x55a..=0x55f
                | 0x589
                | 0x58a
                | 0x5be
                | 0x5c0
                | 0x5c3
                | 0x5c6
                | 0x5f3
                | 0x5f4
                | 0x60c
                | 0x60d
                | 0x61b
                | 0x61f
                | 0x66a..=0x66d
                | 0x6d4
                | 0x964
                | 0x965
                | 0x970
                | 0xe3f
                | 0xe4f
                | 0xe5a
                | 0xe5b
                | 0x2010..=0x2027
                | 0x2030..=0x205e
                | 0x20a0..=0x20c0
                | 0x2190..=0x245f
                | 0x2500..=0x2775
                | 0x2794..=0x2bff
                | 0x2e00..=0x2e5d
                | 0x3001..=0x3003
                | 0x3008..=0x3020
                | 0x3030
                | 0x303d
                | 0x30a0
                | 0x30fb
                | 0xfe10..=0xfe19
                | 0xfe30..=0xfe52
                | 0xfe54..=0xfe66
                | 0xfe68..=0xfe6b
                | 0xff01..=0xff0f
                | 0xff1a..=0xff20
                | 0xff3b..=0xff40
                | 0xff5b..=0xff65
                | 0xffe0..=0xffee
                | 0x1f300..=0x1faff
        )
}

pub(super) fn peel_boundary_punctuation(
    core: &str,
    before: Option<char>,
    after: Option<char>,
) -> (&str, &str, &str) {
    let start = core
        .chars()
        .next()
        .filter(|&first| is_commonmark_punctuation(first) && blocks_flanking(before))
        .map_or(0, char::len_utf8);
    let rest = &core[start..];
    let end = rest
        .chars()
        .next_back()
        .filter(|&last| is_commonmark_punctuation(last) && blocks_flanking(after))
        .map_or(rest.len(), |last| rest.len() - last.len_utf8());
    let middle = &rest[..end];
    let (leading, _, trailing) = split_boundary_whitespace(middle);
    let inner_end = end - trailing.len();
    (
        &core[..start + leading.len()],
        &rest[leading.len().min(inner_end)..inner_end],
        &rest[inner_end..],
    )
}

pub(super) fn split_boundary_whitespace(text: &str) -> (&str, &str, &str) {
    let body = text.trim_start();
    let core = body.trim_end();
    let leading = &text[..text.len() - body.len()];
    (leading, core, &body[core.len()..])
}
