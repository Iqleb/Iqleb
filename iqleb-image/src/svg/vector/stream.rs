use super::REF_MARK;

#[derive(Default)]
pub(super) struct Stream {
    pub(super) content: String,
    gstates: Vec<String>,
    patterns: Vec<usize>,
    xobjects: Vec<usize>,
}

pub(super) fn fixed(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

pub(super) fn num(value: f64) -> String {
    fixed(value, 6)
}

fn named<T: PartialEq>(prefix: char, list: &mut Vec<T>, item: T) -> String {
    let index = list.iter().position(|known| *known == item);
    match index {
        Some(index) => format!("{prefix}{index}"),
        None => {
            list.push(item);
            format!("{prefix}{}", list.len() - 1)
        }
    }
}

impl Stream {
    pub(super) fn gstate(&mut self, dictionary: String) -> String {
        named('G', &mut self.gstates, dictionary)
    }

    pub(super) fn pattern(&mut self, object: usize) -> String {
        named('P', &mut self.patterns, object)
    }

    pub(super) fn xobject(&mut self, object: usize) -> String {
        named('X', &mut self.xobjects, object)
    }

    pub(super) fn resources(&self) -> String {
        let refs = |prefix: char, objects: &[usize]| {
            objects
                .iter()
                .enumerate()
                .map(|(index, object)| format!("/{prefix}{index} {REF_MARK}{object}{REF_MARK}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let gstates = self
            .gstates
            .iter()
            .enumerate()
            .map(|(index, dictionary)| format!("/G{index} {dictionary}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "<< /ExtGState << {gstates} >> /Pattern << {} >> /XObject << {} >> >>",
            refs('P', &self.patterns),
            refs('X', &self.xobjects)
        )
    }
}
