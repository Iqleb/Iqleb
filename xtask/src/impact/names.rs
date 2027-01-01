use super::tokens::Token;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Form {
    Any,
    Bare,
    Method,
    Associated,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Name {
    pub(super) word: String,
    pub(super) form: Form,
    pub(super) owner: String,
    pub(super) private_to: Option<String>,
    pub(super) through_alias: bool,
}

impl Name {
    pub(super) fn new(form: Form, word: &str) -> Self {
        Name {
            word: word.to_string(),
            form,
            owner: String::new(),
            private_to: None,
            through_alias: false,
        }
    }

    pub(super) fn of(mut self, owner: &str) -> Self {
        self.owner = owner.to_string();
        self
    }

    pub(super) fn private_to(mut self, path: Option<&str>) -> Self {
        self.private_to = path.map(String::from);
        self
    }

    pub(super) fn through_alias(mut self, through_alias: bool) -> Self {
        self.through_alias = through_alias;
        self
    }

    pub(super) fn fits<'a>(
        &self,
        tokens: &[Token],
        at: usize,
        self_type: impl Fn() -> Option<&'a str>,
    ) -> bool {
        let before = |distance: usize| at.checked_sub(distance).map_or("", |at| tokens[at].text);
        let after = |distance: usize| tokens.get(at + distance).map_or("", |token| token.text);
        match self.form {
            Form::Any => true,
            Form::Bare => {
                let is_field_label = after(1) == ":" && after(2) != ":";
                let is_member = before(1) == "." && before(2) != ".";
                let is_macro_call = after(1) == "!" && after(2) != "=" && !self.owner.is_empty();
                before(1) != "fn" && !is_member && !is_field_label && !is_macro_call
            }
            Form::Method => before(1) == ".",
            Form::Associated => {
                before(1) == ":"
                    && match before(3) {
                        _ if self.owner.is_empty() => true,
                        ">" => true,
                        "Self" => self_type() == Some(self.owner.as_str()),
                        owner => owner == self.owner,
                    }
            }
        }
    }
}
