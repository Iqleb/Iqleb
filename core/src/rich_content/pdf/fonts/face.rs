use super::*;

const MAX_NAME_SCAN_CHARS: usize = 512;
const MAX_FAMILY_CHARS: usize = 64;
const ITALIC_FLAG: i64 = 1 << 6;
const FORCE_BOLD_FLAG: i64 = 1 << 18;

impl FontDecoder<'_, '_> {
    pub(in crate::rich_content::pdf) fn face(
        &mut self,
        font: Option<&str>,
        control: &WorkControl,
    ) -> Result<Face, SafetyError> {
        let key = font.unwrap_or_default();
        if let Some(face) = self.faces.get(key) {
            return Ok(face.clone());
        }
        self.load_entries(control)?;
        let face = self.resolve_face(font, control)?;
        self.faces.insert(key.to_owned(), face.clone());
        Ok(face)
    }

    fn resolve_face(&self, font: Option<&str>, control: &WorkControl) -> Result<Face, SafetyError> {
        let Some(dictionary) = self.dictionary(font) else {
            return Ok(Face::default());
        };
        let described = match dictionary_entry(dictionary, b"/Subtype", control)? {
            Some(b"/Type0") => descendant_font(dictionary, self.objects, control)?,
            _ => Some(dictionary),
        };
        let flags = match described
            .map(|described| dictionary_entry(described, b"/FontDescriptor", control))
            .transpose()?
            .flatten()
            .and_then(|entry| self.direct(entry))
        {
            Some(descriptor) => dictionary_entry(descriptor, b"/Flags", control)?
                .and_then(|flags| integer_value(flags).ok())
                .unwrap_or(0),
            None => 0,
        };
        let (family, bold, italic) = match base_font(dictionary, control)? {
            Some(base) => family_and_style(&unescaped_name(&base)),
            None => (None, false, false),
        };
        Ok(Face {
            family,
            bold: bold || flags & FORCE_BOLD_FLAG != 0,
            italic: italic || flags & ITALIC_FLAG != 0,
            color: None,
        })
    }
}

fn family_and_style(name: &str) -> (Option<Rc<str>>, bool, bool) {
    let clean: String = name
        .chars()
        .filter(|character| {
            character.is_alphanumeric() || matches!(character, ' ' | '.' | '_' | '-' | ',')
        })
        .take(MAX_NAME_SCAN_CHARS)
        .collect();
    let (family, style) = clean.split_once(['-', ',']).unwrap_or((&clean, ""));
    let style = style.to_ascii_lowercase();
    let bold = ["bold", "black", "heavy"]
        .iter()
        .any(|word| style.contains(word));
    let italic = ["italic", "oblique"]
        .iter()
        .any(|word| style.contains(word));
    let family = family.strip_suffix("MT").unwrap_or(family);
    let family = family.strip_suffix("PS").unwrap_or(family);
    let mut spaced = String::new();
    let mut previous_lower = false;
    for character in family.chars().filter(|c| !matches!(c, '-' | ',')) {
        if previous_lower && character.is_uppercase() {
            spaced.push(' ');
        }
        previous_lower = character.is_lowercase();
        spaced.push(character);
        if spaced.chars().count() >= MAX_FAMILY_CHARS {
            break;
        }
    }
    let spaced: String = spaced.chars().take(MAX_FAMILY_CHARS).collect();
    let spaced = spaced.trim();
    ((!spaced.is_empty()).then(|| Rc::from(spaced)), bold, italic)
}
