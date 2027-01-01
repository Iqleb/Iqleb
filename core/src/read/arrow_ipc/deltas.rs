use arrow::ipc::{DateUnit, DictionaryBatch, Field as IpcField, Precision, Type};
use std::collections::HashMap;

pub(super) const DELTA_COPY_LIMIT: u64 = 28 * 1024 * 1024 * 1024;
pub(super) const BUFFER_PADDING: u64 = 64;
pub(super) const ENTRY_ALLOWANCE: u64 = 16;
pub(super) const COPY_COST_NUM: u64 = 15;
pub(super) const COPY_COST_DEN: u64 = 32;
pub(super) const DELTA_WORK_LIMIT: u64 = 40_000_000_000;
pub(super) const DELTA_FIXED: u64 = 5_000;
pub(super) const DELTA_FIXED_PER_ID: u64 = 27;
pub(super) const ENTRY_STEP: u64 = 200_000;
pub(super) const ENTRY_CLIFF: u64 = 3_000_000;
pub(super) const CLIFF_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const VIEW_BUFFER: u64 = 58;
pub(super) const UNKNOWN_NODE: u64 = 300;
const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub lo: u64,
    pub hi: u64,
    pub top: u64,
    pub step: u64,
    pub cliff: u64,
    pub den: u64,
}

pub(super) const fn flat(ns: u64) -> Node {
    rate(ns * 4, ns * 4)
}

pub(super) const fn rate(lo: u64, hi: u64) -> Node {
    Node {
        lo,
        hi,
        top: hi,
        step: ENTRY_STEP,
        cliff: ENTRY_CLIFF,
        den: 1,
    }
}

const fn top(node: Node, top: u64) -> Node {
    Node { top, ..node }
}

const fn bits(lo: u64, hi: u64, top: u64) -> Node {
    Node {
        top,
        den: 4,
        ..rate(lo, hi)
    }
}

impl Node {
    fn per_entry(&self, entries: u64) -> u64 {
        if entries < self.step {
            self.lo
        } else if entries < self.cliff {
            self.hi
        } else {
            self.top
        }
    }
}

fn node_of(field: IpcField<'_>, floor: Option<Node>) -> Node {
    let node = match field.type_type() {
        Type::Null => flat(1),
        Type::Bool => bits(1, 1, 2),
        Type::Int => match field.type_as_int().map_or(64, |t| t.bitWidth()) {
            ..=8 => top(rate(5, 8), 56),
            9..=16 => top(rate(6, 10), 56),
            17..=32 => top(rate(5, 13), 60),
            _ => top(rate(3, 13), 22),
        },
        Type::FloatingPoint => match field.type_as_floating_point().map(|t| t.precision()) {
            Some(Precision::HALF) => top(rate(14, 18), 56),
            Some(Precision::SINGLE) => top(rate(5, 13), 56),
            _ => top(rate(3, 13), 22),
        },
        Type::Utf8 | Type::Binary => top(rate(3, 13), 26),
        Type::Timestamp | Type::Duration => top(rate(3, 13), 22),
        Type::LargeUtf8 | Type::LargeBinary => top(rate(14, 17), 68),
        Type::Date => match field.type_as_date().map(|t| t.unit()) {
            Some(DateUnit::MILLISECOND) => top(rate(29, 40), 52),
            _ => top(rate(2, 6), 8),
        },
        Type::Time => flat(
            if field.type_as_time().is_some_and(|t| t.bitWidth() <= 32) {
                130
            } else {
                210
            },
        ),
        Type::Interval => top(rate(7, 28), 42),
        Type::Decimal => flat(
            if field.type_as_decimal().is_some_and(|t| t.bitWidth() <= 128) {
                115
            } else {
                260
            },
        ),
        Type::FixedSizeBinary => {
            let width = field
                .type_as_fixed_size_binary()
                .map_or(0, |t| t.byteWidth().clamp(0, 174)) as u64;
            Node {
                cliff: ENTRY_CLIFF.min(CLIFF_BYTES / width.max(1)),
                ..top(
                    rate(58 + width * 2 / 5, 58 + width * 8 / 5),
                    80 + width * 32 / 5,
                )
            }
        }
        Type::List => top(rate(18, 18), 22),
        Type::LargeList => top(rate(24, 24), 52),
        Type::Map => rate(26, 26),
        Type::Struct_ => rate(2, 2),
        Type::Utf8View | Type::BinaryView => top(rate(76, 76), 152),
        Type::ListView | Type::LargeListView | Type::FixedSizeList => flat(8),
        Type::Union => flat(20),
        _ => flat(UNKNOWN_NODE),
    };
    match floor {
        Some(floor) => Node {
            lo: floor.lo.max(node.lo / 2),
            hi: floor.hi.max(node.hi / 2),
            top: floor.top.max(node.top / 2),
            step: node.step.min(floor.step),
            ..node
        },
        None => node,
    }
}

fn push_nodes(
    field: IpcField<'_>,
    root: bool,
    floor: Option<Node>,
    entries: bool,
    out: &mut Vec<Node>,
) {
    if !root && field.dictionary().is_some() {
        out.push(top(rate(3, 13), 60));
        return;
    }
    out.push(node_of(field, floor));
    let children = field.children().map_or(0, |c| c.len() as u64);
    let child_floor = match field.type_type() {
        Type::Struct_ if !entries => Some(Node {
            step: ENTRY_STEP * 4 / children.max(1),
            top: 26.max((children * 13).min(52)),
            ..rate(5, 10.max(children * 13 / 4))
        }),
        _ => None,
    };
    let is_map = field.type_type() == Type::Map;
    for child in field.children().into_iter().flatten() {
        push_nodes(child, false, child_floor, is_map, out);
    }
}

fn is_backed(field: IpcField<'_>) -> bool {
    let bare = match field.type_type() {
        Type::Null => true,
        Type::FixedSizeBinary => field
            .type_as_fixed_size_binary()
            .is_none_or(|t| t.byteWidth() <= 0),
        Type::Struct_ => field.children().is_none_or(|c| c.is_empty()),
        _ => false,
    };
    !bare && field.children().into_iter().flatten().all(is_backed)
}

fn has_views(field: IpcField<'_>) -> bool {
    matches!(field.type_type(), Type::Utf8View | Type::BinaryView)
        || field.children().into_iter().flatten().any(has_views)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Layout {
    pub nodes: Vec<Node>,
    pub views: bool,
    pub backed: bool,
}

pub(super) fn dictionary_layouts<'a>(
    fields: impl IntoIterator<Item = IpcField<'a>>,
) -> HashMap<i64, Layout> {
    let mut layouts = HashMap::new();
    collect_layouts(fields, &mut layouts);
    layouts
}

fn collect_layouts<'a>(
    fields: impl IntoIterator<Item = IpcField<'a>>,
    layouts: &mut HashMap<i64, Layout>,
) {
    for field in fields {
        if let Some(encoding) = field.dictionary() {
            let mut nodes = Vec::new();
            push_nodes(field, true, None, false, &mut nodes);
            layouts.insert(
                encoding.id(),
                Layout {
                    nodes,
                    views: has_views(field),
                    backed: is_backed(field),
                },
            );
        }
        collect_layouts(field.children().into_iter().flatten(), layouts);
    }
}

#[derive(Default)]
struct Held {
    nodes: Vec<u64>,
    bytes: u64,
    copied: u64,
    buffers: u64,
    node_work: u128,
}

fn node_work(layout: Option<&Layout>, at: usize, entries: u64) -> u128 {
    let node = layout
        .and_then(|layout| layout.nodes.get(at))
        .copied()
        .unwrap_or(flat(UNKNOWN_NODE));
    u128::from(entries.saturating_mul(node.per_entry(entries)) / node.den)
}

#[derive(Default)]
pub(super) struct DeltaCopies {
    layouts: HashMap<i64, Layout>,
    held: HashMap<i64, Held>,
    work: u64,
    #[cfg(test)]
    steps: u64,
}

pub(super) struct Message {
    pub id: i64,
    pub is_delta: bool,
    pub bytes: u64,
    pub copied: u64,
    pub buffers: u64,
    pub nodes: Vec<u64>,
}

impl DeltaCopies {
    pub(super) fn new(layouts: HashMap<i64, Layout>) -> Self {
        DeltaCopies {
            layouts,
            ..Default::default()
        }
    }

    #[cfg(test)]
    pub(super) fn work(&self) -> u64 {
        self.work
    }

    #[cfg(test)]
    pub(super) fn steps(&self) -> u64 {
        self.steps
    }

    pub(super) fn plausible(&self, dictionary: &DictionaryBatch<'_>, decoded: u64) -> bool {
        let Some(layout) = self.layouts.get(&dictionary.id()) else {
            return true;
        };
        let room = decoded.saturating_mul(8);
        !layout.backed
            || dictionary
                .data()
                .and_then(|data| data.nodes())
                .is_none_or(|nodes| {
                    nodes
                        .iter()
                        .all(|node| u64::try_from(node.length()).is_ok_and(|n| n <= room))
                })
    }

    pub(super) fn charge_message(
        &mut self,
        dictionary: &DictionaryBatch<'_>,
        bytes: u64,
    ) -> Result<(), u64> {
        let data = dictionary.data();
        let nodes: Vec<u64> = data
            .and_then(|data| data.nodes())
            .map_or_else(Vec::new, |nodes| {
                nodes
                    .iter()
                    .map(|node| u64::try_from(node.length()).unwrap_or(0))
                    .collect()
            });
        let buffers = data
            .and_then(|data| data.buffers())
            .map_or(0, |buffers| buffers.len() as u64);
        let allowance = BUFFER_PADDING
            .saturating_mul(buffers)
            .saturating_add(ENTRY_ALLOWANCE.saturating_mul(nodes.iter().sum()));
        self.charge(Message {
            id: dictionary.id(),
            is_delta: dictionary.isDelta(),
            bytes: bytes.saturating_sub(BUFFER_PADDING.saturating_mul(buffers)),
            copied: bytes.saturating_sub(allowance),
            buffers,
            nodes,
        })
    }

    pub(super) fn charge(&mut self, message: Message) -> Result<(), u64> {
        let layout = self.layouts.get(&message.id);
        let held = self.held.entry(message.id).or_default();
        if !message.is_delta {
            let mut total = 0u128;
            for (at, entries) in message.nodes.iter().enumerate() {
                #[cfg(test)]
                {
                    self.steps += 1;
                }
                total += node_work(layout, at, *entries);
            }
            *held = Held {
                nodes: message.nodes,
                bytes: message.bytes,
                copied: message.copied,
                buffers: message.buffers,
                node_work: total,
            };
            return Ok(());
        }
        for (at, added) in message.nodes.iter().enumerate() {
            #[cfg(test)]
            {
                self.steps += 1;
            }
            match held.nodes.get_mut(at) {
                Some(total) => {
                    held.node_work -= node_work(layout, at, *total);
                    *total = total.saturating_add(*added);
                    held.node_work += node_work(layout, at, *total);
                }
                None => {
                    held.nodes.push(*added);
                    held.node_work += node_work(layout, at, *added);
                }
            }
        }
        held.bytes = held.bytes.saturating_add(message.bytes);
        held.copied = held.copied.saturating_add(message.copied);
        held.buffers = held.buffers.saturating_add(message.buffers);
        let share = (held.bytes / MIB + 1).min(4);
        let ids = self.layouts.len() as u64;
        let mut work = (DELTA_FIXED + DELTA_FIXED_PER_ID * ids) * 4;
        if !layout.is_some_and(|layout| layout.views) {
            work = work
                .saturating_add(held.copied.saturating_mul(share * COPY_COST_NUM) / COPY_COST_DEN);
        }
        work = work.saturating_add(u64::try_from(held.node_work).unwrap_or(u64::MAX));
        if layout.is_some_and(|layout| layout.views) {
            work = work.saturating_add(held.buffers.saturating_mul(VIEW_BUFFER * 4));
        }
        self.work = self.work.saturating_add(work);
        if self.work > DELTA_WORK_LIMIT {
            let scaled =
                u128::from(self.work) * u128::from(DELTA_COPY_LIMIT) / u128::from(DELTA_WORK_LIMIT);
            return Err(u64::try_from(scaled).unwrap_or(u64::MAX));
        }
        Ok(())
    }
}
