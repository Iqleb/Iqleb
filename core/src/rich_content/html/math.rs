use html5ever::{local_name, ns, LocalName};

use super::dom::{Dom, Element, NodeData, NodeId};
use super::findings::Findings;

const INVISIBLE_OPERATORS: std::ops::RangeInclusive<char> = '\u{2061}'..='\u{2064}';

pub(super) fn linear_math(dom: &Dom, id: NodeId, findings: &mut Findings) -> String {
    let mut math = Math {
        dom,
        findings,
        layout: false,
    };
    let text = math.row(id).text;
    if math.layout {
        math.findings.equations += 1;
    }
    text
}

pub(super) fn math_name(element: &Element) -> Option<&str> {
    if element.namespace == ns!(mathml) {
        Some(&element.name)
    } else {
        element.name.strip_prefix("mml:")
    }
}

pub(in crate::rich_content) fn runs_together(before: &str, after: &str) -> bool {
    before.ends_with(char::is_alphanumeric)
        && after
            .trim_start_matches(['.', ','])
            .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '^'))
}

struct Math<'a> {
    dom: &'a Dom,
    findings: &'a mut Findings,
    layout: bool,
}

#[derive(Default)]
struct Piece {
    text: String,
    whole: bool,
    apart: bool,
}

impl Piece {
    fn layout(text: String, whole: bool) -> Self {
        Self {
            text,
            whole,
            apart: true,
        }
    }

    fn grouped(&self) -> String {
        if self.whole || self.text.is_empty() {
            self.text.clone()
        } else {
            format!("({})", self.text)
        }
    }

    fn script(&self, mark: char) -> String {
        if self
            .text
            .chars()
            .all(|c| matches!(c, '′' | '″' | '‴' | '⁗'))
        {
            self.text.clone()
        } else {
            format!("{mark}{}", self.grouped())
        }
    }
}

fn listed(pieces: &[Piece], separator: &str) -> String {
    let texts: Vec<_> = pieces.iter().map(|piece| piece.text.as_str()).collect();
    texts.join(separator)
}

impl Math<'_> {
    fn piece(&mut self, id: NodeId) -> Piece {
        let dom = self.dom;
        match &dom.nodes[id].data {
            NodeData::Text(_) => self.token(id, false),
            NodeData::Element(element) => self.element(id, element),
            NodeData::Document | NodeData::Other => Piece::default(),
        }
    }

    fn element(&mut self, id: NodeId, element: &Element) -> Piece {
        let Some(name) = math_name(element) else {
            return self.token(id, true);
        };
        self.findings.event_attributes += element.event_attributes as usize;
        match name {
            "mi" | "mn" | "mo" | "ms" | "mtext" => {
                let mut piece = self.token(id, name == "mtext");
                piece.apart |= name == "mi" && piece.text.chars().nth(1).is_some();
                piece
            }
            "mrow" | "mstyle" | "mpadded" | "merror" | "mtd" | "math" => self.row(id),
            "semantics" | "maction" => self.parts(id).into_iter().next().unwrap_or_default(),
            "mphantom" | "mspace" | "none" | "mprescripts" => Piece::layout(String::new(), true),
            _ => {
                self.layout = true;
                self.laid_out(id, name, element)
            }
        }
    }

    fn laid_out(&mut self, id: NodeId, name: &str, element: &Element) -> Piece {
        if name == "msqrt" {
            return Piece::layout(format!("\u{221a}({})", self.row(id).text), true);
        }
        if name == "menclose" {
            return self.row(id);
        }
        let parts = self.parts(id);
        let text = match (name, parts.as_slice()) {
            ("mfrac", [above, below]) => {
                let bar = if element
                    .attribute(&local_name!("linethickness"))
                    .is_some_and(is_zero)
                {
                    ' '
                } else {
                    '/'
                };
                format!("{}{bar}{}", above.grouped(), below.grouped())
            }
            ("msup" | "mover", [base, above]) => base.grouped() + &above.script('^'),
            ("msub" | "munder", [base, below]) => base.grouped() + &below.script('_'),
            ("msubsup" | "munderover", [base, below, above]) => {
                base.grouped() + &below.script('_') + &above.script('^')
            }
            ("mroot", [base, index]) => format!("{}^(1/{})", base.grouped(), index.grouped()),
            ("mmultiscripts", [base, ..]) => self.multiscripts(id, base, &parts),
            ("mtable", _) => listed(&parts, "; "),
            ("mtr" | "mlabeledtr", _) => listed(&parts, ", "),
            ("mfenced", _) => {
                let mark = |name: LocalName, default| element.attribute(&name).unwrap_or(default);
                let separator = mark(local_name!("separators"), ",").trim();
                let separator = separator.chars().next().map_or(String::new(), String::from);
                let (open, close) = (
                    mark(local_name!("open"), "("),
                    mark(local_name!("close"), ")"),
                );
                let inside = listed(&parts, &format!("{separator} "));
                return Piece::layout(
                    format!("{open}{inside}{close}"),
                    !open.is_empty() && !close.is_empty(),
                );
            }
            _ => listed(&parts, " "),
        };
        Piece::layout(text, false)
    }

    fn multiscripts(&self, id: NodeId, base: &Piece, parts: &[Piece]) -> String {
        let split = self
            .kept(id)
            .iter()
            .position(|&child| match &self.dom.nodes[child].data {
                NodeData::Element(element) => math_name(element) == Some("mprescripts"),
                _ => false,
            })
            .unwrap_or(parts.len());
        let scripts = |parts: Option<&[Piece]>| -> String {
            parts
                .unwrap_or_default()
                .chunks(2)
                .flat_map(|pair| pair.iter().zip(['_', '^']))
                .map(|(part, mark)| part.script(mark))
                .collect()
        };
        let before = scripts(parts.get(split + 1..));
        let gap = if before.is_empty() { "" } else { " " };
        let after = scripts(parts.get(1..split));
        format!("{before}{gap}{}{after}", base.grouped())
    }

    fn kept(&self, id: NodeId) -> Vec<NodeId> {
        let nodes = &self.dom.nodes;
        nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&child| match &nodes[child].data {
                NodeData::Text(text) => !text.trim_ascii().is_empty(),
                NodeData::Element(_) => true,
                NodeData::Document | NodeData::Other => false,
            })
            .collect()
    }

    fn parts(&mut self, id: NodeId) -> Vec<Piece> {
        let kept = self.kept(id);
        kept.into_iter().map(|child| self.piece(child)).collect()
    }

    fn row(&mut self, id: NodeId) -> Piece {
        let dom = self.dom;
        let mut row = Piece {
            whole: true,
            ..Piece::default()
        };
        let mut gap = false;
        for &child in &dom.nodes[id].children {
            let piece = self.piece(child);
            row.apart |= piece.apart;
            if row.text.is_empty() {
                row.text = piece.text;
                row.whole = piece.whole;
            } else if !piece.text.is_empty() {
                if (gap || piece.apart) && runs_together(&row.text, &piece.text) {
                    row.text.push(' ');
                }
                row.text.push_str(&piece.text);
                row.whole = false;
            } else {
                gap |= piece.apart;
                continue;
            }
            gap = piece.apart;
        }
        row
    }

    fn token(&mut self, id: NodeId, apart: bool) -> Piece {
        let mut raw = String::new();
        match &self.dom.nodes[id].data {
            NodeData::Element(element) if math_name(element).is_some() => {
                self.gather_children(id, &mut raw);
            }
            _ => {
                self.gather(id, &mut raw);
            }
        }
        let visible: String = raw
            .chars()
            .filter(|c| !INVISIBLE_OPERATORS.contains(c))
            .collect();
        let text = visible
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Piece {
            whole: text.chars().nth(1).is_none()
                || text
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '.' | ',')),
            apart: apart || visible.len() < raw.len(),
            text,
        }
    }

    fn gather_children(&mut self, id: NodeId, out: &mut String) {
        let dom = self.dom;
        let mut gap = false;
        for &child in &dom.nodes[id].children {
            let mut text = String::new();
            let apart = self.gather(child, &mut text);
            if (gap || apart) && runs_together(out, &text) {
                out.push(' ');
            }
            gap = apart || (gap && text.is_empty());
            out.push_str(&text);
        }
    }

    fn gather(&mut self, id: NodeId, out: &mut String) -> bool {
        let dom = self.dom;
        let element = match &dom.nodes[id].data {
            NodeData::Text(text) => {
                out.push_str(text);
                return false;
            }
            NodeData::Element(element) => element,
            NodeData::Document | NodeData::Other => return false,
        };
        if math_name(element).is_some() {
            let piece = self.piece(id);
            out.push_str(&piece.text);
            return piece.apart;
        }
        self.findings.event_attributes += element.event_attributes as usize;
        if element.namespace == ns!(svg) {
            self.findings.embedded += 1;
            return true;
        }
        match element.name {
            local_name!("script") => self.findings.scripts += 1,
            local_name!("style") => self.findings.styles += 1,
            local_name!("img") => {
                self.findings.images_dropped += 1;
                out.push_str(element.attribute(&local_name!("alt")).unwrap_or_default());
            }
            _ => {
                self.findings.formatting_plain |= matches!(
                    element.name,
                    local_name!("s")
                        | local_name!("strike")
                        | local_name!("del")
                        | local_name!("sub")
                        | local_name!("sup")
                );
                self.findings.links_dropped +=
                    usize::from(element.attribute(&local_name!("href")).is_some());
                self.gather_children(id, out);
                return !matches!(
                    element.name,
                    local_name!("b")
                        | local_name!("strong")
                        | local_name!("i")
                        | local_name!("em")
                        | local_name!("u")
                        | local_name!("span")
                        | local_name!("a")
                );
            }
        }
        true
    }
}

fn is_zero(length: &str) -> bool {
    length
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
        .parse::<f64>()
        == Ok(0.0)
}
