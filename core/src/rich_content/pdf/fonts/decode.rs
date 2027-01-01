use super::*;
use crate::rich_content::pdf::to_unicode::fold_presentation_forms;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

impl<'a, 'b> FontDecoder<'a, 'b> {
    pub(in crate::rich_content::pdf) fn decode<'t>(
        &mut self,
        font: Option<&str>,
        text: &'t str,
        hex: bool,
        control: &WorkControl,
    ) -> Result<Cow<'t, str>, SafetyError> {
        let key = font.unwrap_or_default();
        if !self.cache.contains_key(key) {
            self.load_entries(control)?;
            let resolved = self.resolve(font, control)?;
            self.cache.insert(key.to_owned(), resolved);
        }
        let remapped = match self.cache[key] {
            Ok((FontCoding::Symbolic(_) | FontCoding::Mapped(_), _)) => true,
            Ok((FontCoding::Undeclared, _)) => hex,
            Ok((FontCoding::Latin(encoding), _)) => {
                text.bytes().any(|byte| encoding.remaps_ascii(byte))
            }
            _ => false,
        };
        if text.is_ascii() && !text.contains('\x7F') && !remapped {
            return Ok(Cow::Borrowed(text));
        }
        let (coding, base) = self.cache[key]
            .as_ref()
            .map_err(|message| unsupported(message.clone()))?;
        match coding {
            FontCoding::Undeclared => Err(unsupported(if text.is_ascii() {
                format!(
                    "PDF hex string in font {base}: the font declares neither an /Encoding nor a /ToUnicode map, so Iqleb cannot tell what its codes mean"
                )
            } else {
                no_encoding_message(base)
            })),
            FontCoding::Utf8 => {
                let bytes = text.chars().map(|character| character as u8).collect();
                String::from_utf8(bytes)
                    .map(|text| Cow::Owned(fold_presentation_forms(&text)))
                    .map_err(|_| {
                    unsupported(format!(
                        "PDF text in font {base} is not valid UTF-8 and the font declares no /Encoding, so Iqleb cannot tell how to read it"
                    ))
                })
            }
            FontCoding::Latin(encoding) => {
                let mut decoded = String::with_capacity(text.len().min(MAX_PREALLOCATED_BYTES));
                for character in text.chars() {
                    let byte = character as u8;
                    decoded.push(if byte < 0x7F && !encoding.remaps_ascii(byte) {
                        character
                    } else {
                        encoding.character(byte).ok_or_else(|| {
                            unsupported(format!(
                                "PDF text in font {base} uses code {byte:#04x}, which {} does not define",
                                encoding.name()
                            ))
                        })?
                    });
                }
                Ok(Cow::Owned(decoded))
            }
            FontCoding::Mapped(map) => {
                let width = map.width();
                let mut decoded = String::new();
                let coverage = self.coverage.entry(key.to_owned()).or_default();
                let mut characters = text.chars();
                while let Some(first) = characters.next() {
                    let mut code = u16::from(first as u8);
                    if width == 2 {
                        let Some(second) = characters.next() else {
                            return Err(unsupported(format!(
                                "PDF text in font {base} ends in half of a two-byte code"
                            )));
                        };
                        code = code << 8 | u16::from(second as u8);
                    }
                    match map.get(code) {
                        Some(mapped_text) => {
                            decoded.push_str(mapped_text);
                            coverage.mapped += 1;
                        }
                        None if width == 2 && coverage.unmapped < coverage.mapped => {
                            coverage.unmapped += 1;
                        }
                        None => return Err(undefined_code(base, code, width)),
                    }
                }
                self.budget
                    .text(decoded.len().saturating_sub(text.len()) as u64)?;
                Ok(Cow::Owned(decoded))
            }
            FontCoding::Symbolic(table) => text
                .chars()
                .map(|character| {
                    let code = character as u8;
                    code.checked_sub(0x20)
                        .and_then(|offset| table.get(usize::from(offset)))
                        .and_then(|unicode| char::from_u32(*unicode))
                        .filter(|decoded| *decoded != '\0')
                        .ok_or_else(|| {
                            unsupported(format!(
                                "PDF text in font {base} uses code {code:#04x}, which has no Unicode mapping"
                            ))
                        })
                })
                .collect::<Result<String, _>>()
                .map(Cow::Owned),
        }
    }

    fn read_map(
        &self,
        entry: &[u8],
        width: usize,
        control: &WorkControl,
    ) -> Result<Result<Rc<ToUnicode>, &'static str>, SafetyError> {
        let Some((id, object)) = first_reference(entry)
            .and_then(|id| Some((id, self.objects.get(&id)?)))
            .filter(|(_, object)| object.stream.is_some())
        else {
            return Ok(Err("an entry that is not a stream"));
        };
        if let Some(map) = self.shared_cache.maps.borrow().get(&(id, width)) {
            return Ok(Ok(map.clone()));
        }
        let mut budget = self.budget.clone();
        let _guard = budget.resolve(PdfObjectRef::new(id.number, id.generation))?;
        let mut bytes = Vec::new();
        let origin = StreamOrigin {
            object: id.number,
            page: None,
        };
        match decode_stream(
            object,
            origin,
            self.objects,
            &mut bytes,
            &mut budget,
            control,
        ) {
            Err(error) if tolerated_content_error(&error) => {
                return Ok(Err("a stream Iqleb cannot decode"))
            }
            decoded => decoded?,
        }
        let map = read_to_unicode(&bytes, width, &mut budget, control)?.map(Rc::new);
        if let Ok(map) = &map {
            self.shared_cache
                .maps
                .borrow_mut()
                .insert((id, width), map.clone());
        }
        Ok(map)
    }

    pub(super) fn resolve(
        &self,
        font: Option<&str>,
        control: &WorkControl,
    ) -> Result<Result<(FontCoding, String), String>, SafetyError> {
        let name = font.unwrap_or("outside any /Tf");
        let dictionary = self.dictionary(font);
        let Some(dictionary) = dictionary else {
            return Ok(Ok((FontCoding::Utf8, name.to_owned())));
        };
        let base = dictionary_entry(dictionary, b"/BaseFont", control)?
            .and_then(|value| value.strip_prefix(b"/"))
            .map_or_else(
                || name.to_owned(),
                |value| String::from_utf8_lossy(value).into_owned(),
            );
        if let Some(table) = symbolic_family(base_font(dictionary, control)?.as_deref()) {
            if !has_custom_encoding(dictionary, control)? {
                return Ok(Ok((FontCoding::Symbolic(table), base)));
            }
        }
        if undecoded_font(dictionary, name, self.objects, control)?.is_some() {
            return Ok(Err(undecoded_error(
                &base,
                dictionary,
                self.objects,
                control,
            )?
            .detail()
            .to_owned()));
        }
        if let Some(entry) = dictionary_entry(dictionary, b"/ToUnicode", control)? {
            let width = if dictionary_entry(dictionary, b"/Subtype", control)? == Some(b"/Type0") {
                2
            } else {
                1
            };
            return match self.read_map(entry, width, control)? {
                Ok(map) => Ok(Ok((FontCoding::Mapped(map), base))),
                Err(reason) => Err(unsupported(format!(
                    "PDF text in font {base} uses an encoding Iqleb does not decode (a /ToUnicode map with {reason})"
                ))),
            };
        }
        let coding = match dictionary_entry(dictionary, b"/Encoding", control)? {
            None if standard_text_font(&base) => Some(FontCoding::Latin(LatinEncoding::Standard)),
            None => Some(FontCoding::Undeclared),
            Some(entry) => match resolve_encoding(entry, self.objects) {
                Some(encoding) if encoding.starts_with(b"<<") => Some(FontCoding::Latin(
                    dictionary_entry(encoding, b"/BaseEncoding", control)?
                        .and_then(LatinEncoding::from_name)
                        .unwrap_or(LatinEncoding::Standard),
                )),
                Some(name) => LatinEncoding::from_name(name).map(FontCoding::Latin),
                None => None,
            },
        };
        Ok(coding
            .map(|coding| (coding, base.clone()))
            .ok_or_else(|| no_encoding_message(&base)))
    }
}

fn undefined_code(base: &str, code: u16, width: usize) -> SafetyError {
    unsupported(format!(
        "PDF text in font {base} uses code {code:#0digits$x}, which its /ToUnicode map does not define",
        digits = 2 + 2 * width
    ))
}
