use html5ever::local_name;

use super::super::odt::format_number;
use super::super::ListItem;
use super::build::{BuildError, Builder, Context, ListState};
use super::dom::{Element, NodeData, NodeId};
use super::limits::LAST_LIST_LEVEL;

pub(in crate::rich_content) const LIST_FORMATS: [&str; 5] = ["1", "a", "A", "i", "I"];

pub(in crate::rich_content) fn marker_format(kind: Option<&str>) -> Option<&'static str> {
    let kind = kind?.trim();
    LIST_FORMATS.into_iter().find(|format| *format == kind)
}

pub(in crate::rich_content) fn ordered_marker(number: u32, format: &str) -> String {
    let format = if number == 0 { "1" } else { format };
    format!("{}.", format_number(number, format))
}

pub(in crate::rich_content) fn collapse_spaces(
    text: &str,
    mut previous_space: bool,
    is_space: fn(char) -> bool,
) -> String {
    let mut collapsed = String::new();
    for character in text.chars() {
        let space = is_space(character);
        if !space {
            collapsed.push(character);
        } else if !previous_space {
            collapsed.push(' ');
        }
        previous_space = space;
    }
    collapsed
}

impl Builder<'_> {
    pub(super) fn list(
        &mut self,
        id: NodeId,
        element: &Element,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        self.flush();
        let ordered = element.name == local_name!("ol");
        let reversed = ordered && element.attribute(&local_name!("reversed")).is_some();
        let start = element
            .attribute(&local_name!("start"))
            .and_then(|value| value.trim().parse::<i64>().ok());
        let first = match (start, reversed) {
            (Some(start), _) => start,
            (None, true) => self.direct_items(id),
            (None, false) => 1,
        };
        self.lists.push(ListState {
            ordered,
            format: marker_format(element.attribute(&local_name!("type"))).unwrap_or("1"),
            next: first,
            step: if reversed { -1 } else { 1 },
        });
        let walked = self.children(id, context, depth);
        self.flush();
        self.lists.pop();
        if self.lists.is_empty() {
            self.release_last_tight();
        }
        walked
    }

    fn direct_items(&self, id: NodeId) -> i64 {
        let items = self.dom.nodes[id]
            .children
            .iter()
            .filter(|&&child| match &self.dom.nodes[child].data {
                NodeData::Element(element) => element.is_html(&local_name!("li")),
                _ => false,
            })
            .count();
        i64::try_from(items).unwrap_or(i64::MAX)
    }

    pub(super) fn list_item(
        &mut self,
        id: NodeId,
        element: &Element,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        self.flush();
        let item = self.next_item(element);
        self.pending_item = Some(item);
        self.item_depth += 1;
        let walked = self.children(id, context, depth);
        self.flush();
        self.item_depth -= 1;
        self.pending_item = None;
        walked
    }

    fn next_item(&mut self, element: &Element) -> ListItem {
        let depth = self.lists.len().saturating_sub(1);
        if depth > LAST_LIST_LEVEL {
            self.findings.list_depth = true;
        }
        let level = depth.min(LAST_LIST_LEVEL);
        let explicit = element
            .attribute(&local_name!("value"))
            .and_then(|value| value.trim().parse::<i64>().ok());
        let own_format = marker_format(element.attribute(&local_name!("type")));
        let numbered = self
            .lists
            .last_mut()
            .filter(|list| list.ordered)
            .map(|list| {
                let number = explicit.unwrap_or(list.next);
                list.next = number.saturating_add(list.step);
                let number = u32::try_from(number.max(0)).unwrap_or(u32::MAX);
                (number, own_format.unwrap_or(list.format))
            });
        ListItem {
            level: level as u8,
            number: numbered.map(|(number, _)| number),
            marker: numbered.map_or_else(
                || if level % 3 == 1 { "o" } else { "•" }.to_owned(),
                |(number, format)| ordered_marker(number, format),
            ),
        }
    }
}
