use std::borrow::Cow;

const ESCAPE: char = '\u{1b}';
const CSI: char = '\u{9b}';

pub(super) fn strip(text: &str) -> Cow<'_, str> {
    if !text.contains([ESCAPE, CSI]) {
        return Cow::Borrowed(text);
    }
    let mut kept = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            ESCAPE => match characters.next() {
                Some('[') => skip_sequence(&mut characters),
                Some(']') => skip_string(&mut characters),
                _ => {}
            },
            CSI => skip_sequence(&mut characters),
            other => kept.push(other),
        }
    }
    Cow::Owned(kept)
}

fn skip_sequence(characters: &mut impl Iterator<Item = char>) {
    for character in characters {
        if ('\u{40}'..='\u{7e}').contains(&character) {
            break;
        }
    }
}

fn skip_string(characters: &mut std::iter::Peekable<impl Iterator<Item = char>>) {
    while let Some(character) = characters.next() {
        match character {
            '\u{7}' => break,
            ESCAPE if characters.peek() == Some(&'\\') => {
                characters.next();
                break;
            }
            _ => {}
        }
    }
}
