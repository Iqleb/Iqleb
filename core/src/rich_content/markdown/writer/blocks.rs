use super::*;

impl<'a> MarkdownWriter<'a> {
    pub(super) fn push_block(&mut self, block: &str) {
        if block.is_empty() {
            return;
        }
        if !self.output.is_empty() {
            self.output.push('\n');
        }
        self.output.push_str(block);
        self.output.push('\n');
    }

    pub(super) fn enter_item_table(&mut self, table: &SimpleTable) -> Option<OpenListItem> {
        match table.list_level {
            Some(level) => self.enter_item(level),
            None => {
                self.open_list_items.clear();
                None
            }
        }
    }

    pub(super) fn enter_item(&mut self, level: u8) -> Option<OpenListItem> {
        let position = self
            .open_list_items
            .iter()
            .rposition(|open| open.level == level);
        let Some(position) = position else {
            self.open_list_items.clear();
            return None;
        };
        self.open_list_items.truncate(position + 1);
        let item = &mut self.open_list_items[position];
        let blank = std::mem::take(&mut item.blank);
        let item = item.clone();
        if blank {
            self.output.pop();
        }
        Some(item)
    }

    pub(super) fn warn_changed_marker(&mut self, item: &ListItem, location: &str) {
        let marker = item.marker.trim_matches(['(', ')', '.', ' ']);
        if item
            .number
            .is_some_and(|number| marker != number.to_string())
        {
            self.warn_location(
                location.into(),
                "list marker",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "Markdown numbers list items with digits; any other marker, such as a letter, a roman number or 2.1, is written as the item's number, so a reference to it in the text may no longer match.",
                MarkdownReason::ListMarkerChanged,
            );
        }
    }

    pub(super) fn write_list_item(&mut self, item: &ListItem, inline: &str) -> String {
        let mut closed = Vec::new();
        while let Some(open) = self.open_list_items.pop_if(|open| open.level >= item.level) {
            closed.push(open);
        }
        let indent = self
            .open_list_items
            .last()
            .map_or(0, |parent| parent.content_indent);
        let sibling = closed.into_iter().find(|open| open.indent == indent);
        let delimiter = match (sibling, item.number) {
            (
                Some(OpenListItem {
                    number: Some(previous),
                    delimiter,
                    ..
                }),
                Some(number),
            ) if previous.checked_add(1) != Some(number) => {
                if delimiter == '.' {
                    ')'
                } else {
                    '.'
                }
            }
            (
                Some(OpenListItem {
                    number: Some(_),
                    delimiter,
                    ..
                }),
                Some(_),
            ) => delimiter,
            _ => '.',
        };
        let marker = item
            .number
            .map_or_else(|| "-".to_owned(), |number| format!("{number}{delimiter}"));
        let content_indent = indent + marker.len() + 1;
        let continuation = format!("\n{}", " ".repeat(content_indent));
        self.open_list_items.push(OpenListItem {
            level: item.level,
            indent,
            content_indent,
            continuation: continuation.clone(),
            number: item.number,
            delimiter,
            blank: inline.is_empty(),
        });
        let padding = " ".repeat(indent);
        if inline.is_empty() {
            return format!("{padding}{marker}");
        }
        format!("{padding}{marker} {}", inline.replace('\n', &continuation))
    }
}

pub(super) fn indent_lines(block: &str, continuation: &str) -> String {
    format!(
        "{}{}",
        &continuation[1..],
        block.replace('\n', continuation)
    )
}
