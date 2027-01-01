use super::*;

pub(super) fn is_drop_cap_text(paragraph: &Paragraph) -> bool {
    let mut characters = paragraph.runs.iter().flat_map(|run| run.text.chars());
    (1..=3).contains(&characters.clone().count()) && !characters.any(char::is_control)
}

pub(super) fn join_drop_cap(
    cap: Option<Paragraph>,
    paragraph: &mut Paragraph,
    is_cap: bool,
) -> (Option<Paragraph>, usize) {
    match cap {
        Some(mut cap) if !is_cap => {
            let joined = cap.runs.len();
            cap.runs.append(&mut paragraph.runs);
            paragraph.runs = cap.runs;
            (None, joined)
        }
        other => (other, 0),
    }
}

pub(super) fn push_paragraph(
    blocks: &mut Vec<ParsedBlock>,
    paragraph: Option<Paragraph>,
) -> Result<(), SafetyError> {
    if let Some(paragraph) = paragraph {
        count_node(blocks)?;
        blocks.push(ParsedBlock::Block(DocumentBlock::Paragraph(paragraph)));
    }
    Ok(())
}

pub(super) fn join_deleted_mark(
    pending: &mut Option<Paragraph>,
    paragraph: &mut Paragraph,
) -> usize {
    pending.take().map_or(0, |mut previous| {
        let joined = previous.runs.len();
        previous.runs.append(&mut paragraph.runs);
        paragraph.runs = previous.runs;
        joined
    })
}
