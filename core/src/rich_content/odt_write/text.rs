use std::borrow::Cow;

pub(super) fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'']) {
        return Cow::Borrowed(text);
    }
    let mut output = String::new();
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            other => output.push(other),
        }
    }
    Cow::Owned(output)
}

pub(super) struct Spacing {
    open: bool,
    pending_spaces: usize,
}

impl Spacing {
    pub(super) fn new() -> Self {
        Self {
            open: true,
            pending_spaces: 0,
        }
    }

    pub(super) fn encode(&mut self, text: &str, last_run: bool, output: &mut String) {
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            let final_character = last_run && characters.peek().is_none();
            match character {
                ' ' if self.open || final_character => {
                    self.pending_spaces += 1;
                }
                ' ' => {
                    self.flush_spaces(output);
                    output.push(' ');
                    self.open = true;
                }
                '\t' => {
                    self.flush_spaces(output);
                    output.push_str("<text:tab/>");
                    self.open = true;
                }
                '\n' => {
                    self.flush_spaces(output);
                    output.push_str("<text:line-break/>");
                    self.open = true;
                }
                other => {
                    self.flush_spaces(output);
                    output.push_str(&escape(other.encode_utf8(&mut [0; 4])));
                    self.open = false;
                }
            }
        }
    }

    pub(super) fn end_run(&mut self, output: &mut String) {
        self.flush_spaces(output);
    }

    fn flush_spaces(&mut self, output: &mut String) {
        match self.pending_spaces {
            0 => {}
            1 => output.push_str("<text:s/>"),
            count => {
                output.push_str("<text:s text:c=\"");
                output.push_str(&count.to_string());
                output.push_str("\"/>");
            }
        }
        self.pending_spaces = 0;
    }
}

pub(super) fn style_id(name: &str) -> String {
    let mut output = String::new();
    for character in name.chars() {
        if character.is_ascii_alphanumeric() || character == '-' {
            output.push(character);
        } else {
            output.push_str(&format!("_{:x}_", character as u32));
        }
    }
    if output.starts_with(|first: char| !first.is_ascii_alphabetic()) {
        output.insert_str(0, "S_");
    }
    output
}
