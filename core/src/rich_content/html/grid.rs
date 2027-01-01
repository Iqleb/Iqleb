use html5ever::{local_name, ns, LocalName};
use std::sync::Arc;

use super::dom::{Dom, Element, NodeData, NodeId, DOCUMENT};
use super::findings::Findings;
use super::limits::MAX_COLUMN_SPAN;
use super::math::{linear_math, math_name};
use super::{encoding, parse, EncodingError, HtmlReadError, MAX_HTML_INPUT_BYTES};

const MAX_GRID_CELLS: u64 = 4_000_000;
const MAX_REPEATED_TEXT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_GRID_COLUMNS: usize = 2_048;
const MAX_ROW_SPAN: usize = 65_534;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn step() {
    STEPS.with(|steps| steps.set(steps.get() + 1));
}

#[cfg(test)]
fn table_work(html: &str) -> (u64, u64) {
    STEPS.with(|steps| steps.set(0));
    let dom = parse(html, &|| false).unwrap_or_else(|_| panic!("the page parses"));
    let mut budget = GridBudget::default();
    let read = find_tables(&dom, DOCUMENT, &mut Vec::new(), &mut budget, &|| false);
    assert!(read.is_ok());
    (STEPS.with(|steps| steps.get()), budget.cells)
}

#[cfg(test)]
mod steps_tests;

pub(crate) struct HtmlTable {
    pub header: Vec<String>,
    pub rows: Vec<Vec<Arc<str>>>,
    pub expanded: u64,
    pub nested: u64,
    pub equations: usize,
    pub captions: Vec<String>,
}

pub(crate) struct HtmlTables {
    pub tables: Vec<HtmlTable>,
}

struct Cell {
    text: Arc<str>,
    header: bool,
    columns: usize,
    rows: usize,
}

struct RawRow {
    cells: Vec<Cell>,
    in_head: bool,
    section: NodeId,
}

pub(crate) fn read_tables(
    bytes: &[u8],
    cancelled: &dyn Fn() -> bool,
) -> Result<HtmlTables, HtmlReadError> {
    if bytes.len() > MAX_HTML_INPUT_BYTES {
        return Err(HtmlReadError::InputTooLarge {
            actual: bytes.len(),
            limit: MAX_HTML_INPUT_BYTES,
        });
    }
    let decoded = encoding::decode(bytes).map_err(|EncodingError::Unsupported(label)| {
        HtmlReadError::UnsupportedEncoding { label }
    })?;
    let dom = parse(&decoded.text, cancelled)?;
    drop(decoded);
    let mut tables = Vec::new();
    let mut budget = GridBudget::default();
    find_tables(&dom, DOCUMENT, &mut tables, &mut budget, cancelled)?;
    Ok(HtmlTables { tables })
}

#[derive(Default)]
struct GridBudget {
    cells: u64,
    repeated: u64,
}

impl GridBudget {
    fn take(&mut self, count: u64) -> Result<(), HtmlReadError> {
        self.cells = self.cells.saturating_add(count);
        if self.cells > MAX_GRID_CELLS {
            return Err(HtmlReadError::LimitExceeded {
                resource: "expanded table cells",
                limit: MAX_GRID_CELLS as usize,
            });
        }
        Ok(())
    }

    fn repeat(&mut self, text: &str, times: usize) -> Result<(), HtmlReadError> {
        self.repeated = self
            .repeated
            .saturating_add((text.len() as u64).saturating_mul(times as u64));
        if self.repeated > MAX_REPEATED_TEXT_BYTES {
            return Err(HtmlReadError::LimitExceeded {
                resource: "repeated table text bytes",
                limit: MAX_REPEATED_TEXT_BYTES as usize,
            });
        }
        Ok(())
    }
}

fn element(dom: &Dom, node: NodeId) -> Option<&Element> {
    match &dom.nodes[node].data {
        NodeData::Element(element) if element.namespace == ns!(html) => Some(element),
        _ => None,
    }
}

fn is(dom: &Dom, node: NodeId, name: &LocalName) -> bool {
    element(dom, node).is_some_and(|element| element.name == *name)
}

fn find_tables(
    dom: &Dom,
    node: NodeId,
    out: &mut Vec<HtmlTable>,
    budget: &mut GridBudget,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), HtmlReadError> {
    for &child in &dom.nodes[node].children {
        if cancelled() {
            return Err(HtmlReadError::Cancelled);
        }
        if is(dom, child, &local_name!("table")) {
            out.push(build_table(dom, child, budget)?);
        } else {
            find_tables(dom, child, out, budget, cancelled)?;
        }
    }
    Ok(())
}

fn span(element: &Element, name: &LocalName, limit: usize) -> usize {
    element
        .attribute(name)
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .map_or(1, |value| value.clamp(1, limit))
}

pub(super) fn push_text(
    dom: &Dom,
    node: NodeId,
    text: &mut String,
    nested: &mut u64,
    findings: &mut Findings,
) {
    for &child in &dom.nodes[node].children {
        match &dom.nodes[child].data {
            NodeData::Text(value) => text.push_str(value),
            NodeData::Element(element) if math_name(element).is_some() => {
                text.push(' ');
                text.push_str(&linear_math(dom, child, findings));
                text.push(' ');
            }
            NodeData::Element(element) if element.namespace == ns!(html) => {
                let name = &element.name;
                if *name == local_name!("script") || *name == local_name!("style") {
                    continue;
                }
                if *name == local_name!("table") {
                    *nested += 1;
                }
                let block = !is_inline(name);
                if block {
                    text.push(' ');
                }
                push_text(dom, child, text, nested, findings);
                if block {
                    text.push(' ');
                }
            }
            _ => {}
        }
    }
}

fn push_alternatives(dom: &Dom, node: NodeId, text: &mut String) {
    for &child in &dom.nodes[node].children {
        if let Some(image) =
            element(dom, child).filter(|element| element.name == local_name!("img"))
        {
            text.push_str(image.attribute(&local_name!("alt")).unwrap_or(""));
            text.push(' ');
        }
        push_alternatives(dom, child, text);
    }
}

fn text_of(dom: &Dom, node: NodeId, nested: &mut u64, findings: &mut Findings) -> String {
    let mut text = String::new();
    push_text(dom, node, &mut text, nested, findings);
    let words = collapsed(&text);
    if !words.is_empty() {
        return words;
    }
    text.clear();
    push_alternatives(dom, node, &mut text);
    collapsed(&text)
}

fn captions(dom: &Dom, table: NodeId) -> Vec<String> {
    dom.nodes[table]
        .children
        .iter()
        .filter(|&&child| is(dom, child, &local_name!("caption")))
        .map(|&caption| text_of(dom, caption, &mut 0, &mut Findings::default()))
        .filter(|caption| !caption.is_empty())
        .collect()
}

fn is_inline(name: &LocalName) -> bool {
    matches!(
        *name,
        local_name!("a")
            | local_name!("abbr")
            | local_name!("b")
            | local_name!("bdi")
            | local_name!("bdo")
            | local_name!("big")
            | local_name!("cite")
            | local_name!("code")
            | local_name!("data")
            | local_name!("del")
            | local_name!("dfn")
            | local_name!("em")
            | local_name!("font")
            | local_name!("i")
            | local_name!("ins")
            | local_name!("kbd")
            | local_name!("mark")
            | local_name!("nobr")
            | local_name!("q")
            | local_name!("rp")
            | local_name!("rt")
            | local_name!("ruby")
            | local_name!("s")
            | local_name!("samp")
            | local_name!("small")
            | local_name!("span")
            | local_name!("strike")
            | local_name!("strong")
            | local_name!("sub")
            | local_name!("sup")
            | local_name!("time")
            | local_name!("tt")
            | local_name!("u")
            | local_name!("var")
            | local_name!("wbr")
    )
}

fn collapsed(raw: &str) -> String {
    let mut out = String::new();
    for word in raw.split([' ', '\t', '\n', '\r', '\u{c}']) {
        if word.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn raw_rows(dom: &Dom, table: NodeId, nested: &mut u64, findings: &mut Findings) -> Vec<RawRow> {
    let mut rows = Vec::new();
    let mut footer = Vec::new();
    for &child in &dom.nodes[table].children {
        if is(dom, child, &local_name!("thead"))
            || is(dom, child, &local_name!("tbody"))
            || is(dom, child, &local_name!("tfoot"))
        {
            let in_head = is(dom, child, &local_name!("thead"));
            let target = if is(dom, child, &local_name!("tfoot")) {
                &mut footer
            } else {
                &mut rows
            };
            for &row in &dom.nodes[child].children {
                if is(dom, row, &local_name!("tr")) {
                    target.push(raw_row(dom, row, in_head, child, nested, findings));
                }
            }
        }
    }
    rows.append(&mut footer);
    rows
}

fn raw_row(
    dom: &Dom,
    row: NodeId,
    in_head: bool,
    section: NodeId,
    nested: &mut u64,
    findings: &mut Findings,
) -> RawRow {
    let mut cells = Vec::new();
    for &child in &dom.nodes[row].children {
        let Some(element) = element(dom, child) else {
            continue;
        };
        let header = element.name == local_name!("th");
        if !header && element.name != local_name!("td") {
            continue;
        }
        cells.push(Cell {
            text: text_of(dom, child, nested, findings).into(),
            header,
            columns: span(element, &local_name!("colspan"), MAX_COLUMN_SPAN),
            rows: span(element, &local_name!("rowspan"), MAX_ROW_SPAN),
        });
    }
    RawRow {
        cells,
        in_head,
        section,
    }
}

fn widen(header: &mut Vec<String>, width: usize) {
    while header.len() < width {
        header.push(String::new());
    }
}

fn add_to_header(header: &mut Vec<String>, column: usize, cell: &Cell) {
    let end = column + cell.columns;
    widen(header, end);
    for name in &mut header[column..end] {
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(&cell.text);
    }
}

fn build_table(
    dom: &Dom,
    table: NodeId,
    budget: &mut GridBudget,
) -> Result<HtmlTable, HtmlReadError> {
    let mut nested = 0;
    let mut findings = Findings::default();
    let raw = raw_rows(dom, table, &mut nested, &mut findings);
    let header_rows = match raw.first() {
        Some(first) if first.in_head => raw.iter().take_while(|row| row.in_head).count(),
        Some(first) if !first.cells.is_empty() && first.cells.iter().all(|cell| cell.header) => 1,
        _ => 0,
    };
    let mut header: Vec<String> = Vec::new();
    let blank: Arc<str> = Arc::from("");
    let mut pending: Vec<Option<(usize, Arc<str>)>> = Vec::new();
    let mut grid: Vec<Vec<Arc<str>>> = Vec::new();
    let mut emitted = 0u64;
    let mut width = 0usize;
    for (index, row) in raw.iter().enumerate() {
        if index > 0 && raw[index - 1].section != row.section {
            pending.clear();
        }
        let mut out: Vec<Arc<str>> = Vec::new();
        let mut column = 0usize;
        let mut next = row.cells.iter().peekable();
        loop {
            while let Some(Some((left, text))) = pending.get_mut(column) {
                budget.repeat(text, 1)?;
                out.push(text.clone());
                *left -= 1;
                if *left == 0 {
                    pending[column] = None;
                }
                column += 1;
            }
            let Some(cell) = next.next() else { break };
            let columns = cell.columns;
            if column + columns > MAX_GRID_COLUMNS {
                return Err(HtmlReadError::LimitExceeded {
                    resource: "table columns",
                    limit: MAX_GRID_COLUMNS,
                });
            }
            if pending.len() < column + columns {
                while pending.len() < column + columns {
                    pending.push(None);
                }
            }
            budget.repeat(&cell.text, columns - 1)?;
            if index < header_rows && !cell.text.is_empty() {
                add_to_header(&mut header, column, cell);
            }
            for offset in 0..columns {
                out.push(cell.text.clone());
                pending[column + offset] =
                    (cell.rows > 1).then(|| (cell.rows - 1, cell.text.clone()));
            }
            column += columns;
        }
        while matches!(pending.last(), Some(None)) {
            #[cfg(test)]
            step();
            pending.pop();
        }
        while column < pending.len() {
            #[cfg(test)]
            step();
            if let Some((left, text)) = &mut pending[column] {
                budget.repeat(text, 1)?;
                out.push(text.clone());
                *left -= 1;
                if *left == 0 {
                    pending[column] = None;
                }
            } else {
                out.push(blank.clone());
            }
            column += 1;
        }
        budget.take(out.len() as u64)?;
        emitted += out.len() as u64;
        width = width.max(out.len());
        grid.push(out);
    }
    let sources: u64 = raw.iter().map(|row| row.cells.len() as u64).sum();
    let expanded = emitted.saturating_sub(sources);
    budget.take((width * grid.len()) as u64 - emitted)?;
    for row in &mut grid {
        while row.len() < width {
            row.push(blank.clone());
        }
    }
    widen(&mut header, width);
    grid.drain(..header_rows);
    Ok(HtmlTable {
        header,
        rows: grid,
        expanded,
        nested,
        equations: findings.equations,
        captions: captions(dom, table),
    })
}
