use super::*;

impl<'a, 'b> FontDecoder<'a, 'b> {
    pub(in crate::rich_content::pdf) fn new(
        fonts: Option<&'a [u8]>,
        objects: &'a BTreeMap<ObjectId, RawObject<'b>>,
        budget: PdfBudget<'a>,
        shared_cache: Rc<FontCache>,
    ) -> Self {
        Self {
            shared_cache,
            fonts,
            objects,
            budget,
            entries: None,
            cache: BTreeMap::new(),
            widths: BTreeMap::new(),
            faces: BTreeMap::new(),
            coverage: BTreeMap::new(),
        }
    }

    pub(in crate::rich_content::pdf) fn advance(
        &mut self,
        font: Option<&str>,
        text: &str,
        control: &WorkControl,
    ) -> Result<Advance, SafetyError> {
        let key = font.unwrap_or_default();
        if !self.widths.contains_key(key) {
            self.load_entries(control)?;
            let widths = self.resolve_widths(font, control)?;
            self.widths.insert(key.to_owned(), widths);
        }
        let widths = &self.widths[key];
        Ok(Advance {
            glyph_em: widths.advance_em(text),
            code_len: widths.code_len(),
            utf8: self.dictionary(font).is_none(),
        })
    }

    pub(super) fn load_entries(&mut self, control: &WorkControl) -> Result<(), SafetyError> {
        if let (None, Some(fonts)) = (&self.entries, self.fonts) {
            self.entries = Some(self.shared_cache.entries().get(
                fonts,
                &mut self.budget,
                || font_entries(fonts, control),
            )?);
        }
        Ok(())
    }

    pub(super) fn dictionary(&self, font: Option<&str>) -> Option<&'a [u8]> {
        let (start, end) = match (&self.entries, font) {
            (Some(entries), Some(font)) => entries.get(font).copied(),
            _ => None,
        }?;
        self.direct(&self.fonts?[start..end])
    }

    pub(super) fn direct(&self, entry: &'a [u8]) -> Option<&'a [u8]> {
        if entry.starts_with(b"<<") || entry.starts_with(b"[") {
            Some(entry)
        } else {
            first_reference(entry)
                .and_then(|id| self.objects.get(&id))
                .map(|object| object.dict)
        }
    }

    fn resolve_widths(
        &self,
        font: Option<&str>,
        control: &WorkControl,
    ) -> Result<FontWidths, SafetyError> {
        let Some(dictionary) = self.dictionary(font) else {
            return Ok(FontWidths::Utf8Estimate);
        };
        if dictionary_entry(dictionary, b"/Subtype", control)? == Some(b"/Type0") {
            return self.composite_widths(dictionary, control);
        }
        if let Some(entry) = dictionary_entry(dictionary, b"/Widths", control)? {
            let widths: Option<Vec<f64>> = self
                .direct(entry)
                .and_then(|array| array.strip_prefix(b"[")?.strip_suffix(b"]"))
                .and_then(|array| std::str::from_utf8(array).ok())
                .and_then(|array| {
                    array
                        .split_ascii_whitespace()
                        .take(MAX_FONT_WIDTHS)
                        .map(|width| width.parse::<f64>().ok().filter(|width| width.is_finite()))
                        .collect()
                });
            if let Some(widths) = widths {
                let first = dictionary_entry(dictionary, b"/FirstChar", control)?
                    .and_then(|first| std::str::from_utf8(first).ok()?.parse::<u32>().ok())
                    .unwrap_or(0);
                let descriptor = dictionary_entry(dictionary, b"/FontDescriptor", control)?
                    .and_then(|entry| self.direct(entry));
                let missing = match descriptor {
                    Some(descriptor) => dictionary_entry(descriptor, b"/MissingWidth", control)?
                        .and_then(|width| std::str::from_utf8(width).ok()?.parse::<f64>().ok())
                        .filter(|width| width.is_finite()),
                    None => None,
                };
                let scale = self.glyph_scale(dictionary, control)?;
                return Ok(FontWidths::Listed {
                    first,
                    widths: widths.into_iter().map(|width| width * scale).collect(),
                    missing: missing.map_or(500.0, |missing| missing * scale),
                });
            }
        }
        let Some(table) = base_font(dictionary, control)?
            .and_then(|base| standard_widths::standard_widths(&base))
        else {
            return Ok(FontWidths::Estimate);
        };
        let encoding = match self.resolve(font, control)? {
            Ok((FontCoding::Latin(encoding), _)) => Some(encoding),
            _ => None,
        };
        Ok(FontWidths::Standard(table, encoding))
    }

    fn glyph_scale(&self, dictionary: &[u8], control: &WorkControl) -> Result<f64, SafetyError> {
        if dictionary_entry(dictionary, b"/Subtype", control)? != Some(b"/Type3") {
            return Ok(1.0);
        }
        let matrix: Option<Vec<f64>> = dictionary_entry(dictionary, b"/FontMatrix", control)?
            .and_then(|entry| self.direct(entry))
            .and_then(|array| array.strip_prefix(b"[")?.strip_suffix(b"]"))
            .and_then(|array| std::str::from_utf8(array).ok())
            .and_then(|array| {
                array
                    .split_ascii_whitespace()
                    .take(7)
                    .map(|value| value.parse::<f64>().ok().filter(|value| value.is_finite()))
                    .collect()
            });
        Ok(match matrix.as_deref() {
            Some(&[a, 0.0, 0.0, _, _, _]) if a > 0.0 => a * 1_000.0,
            _ => 1.0,
        })
    }

    fn composite_widths(
        &self,
        dictionary: &[u8],
        control: &WorkControl,
    ) -> Result<FontWidths, SafetyError> {
        let key = dictionary.as_ptr() as usize;
        if let Some((default, spans)) = self.shared_cache.widths.borrow().get(&key) {
            return Ok(FontWidths::Composite {
                default: *default,
                spans: spans.clone(),
            });
        }
        let descendant = descendant_font(dictionary, self.objects, control)?;
        let default = match descendant {
            Some(descendant) => dictionary_entry(descendant, b"/DW", control)?
                .and_then(|width| std::str::from_utf8(width).ok()?.parse::<f64>().ok())
                .filter(|width| width.is_finite()),
            None => None,
        }
        .unwrap_or(1_000.0);
        let mut spans = Vec::new();
        if let Some(array) = descendant
            .map(|descendant| dictionary_entry(descendant, b"/W", control))
            .transpose()?
            .flatten()
            .and_then(|entry| self.direct(entry))
        {
            read_composite_widths(array, &mut spans, control)?;
        }
        spans.sort_by_key(|span| span.0);
        let spans = Rc::new(spans);
        self.shared_cache
            .widths
            .borrow_mut()
            .insert(key, (default, spans.clone()));
        Ok(FontWidths::Composite { default, spans })
    }
}

fn read_composite_widths(
    array: &[u8],
    spans: &mut Vec<(u16, u16, f64)>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let mut lexer = Lexer {
        bytes: array,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"[") {
        return Ok(());
    }
    let number = |token: Option<&[u8]>| -> Option<f64> {
        std::str::from_utf8(token?)
            .ok()?
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    };
    while spans.len() < MAX_COMPOSITE_WIDTHS {
        let Some(first) = number(lexer.syntax_token(control)?) else {
            return Ok(());
        };
        let Some(first) = u16::try_from(first as i64).ok().filter(|_| first >= 0.0) else {
            return Ok(());
        };
        let position = lexer.position;
        if lexer.syntax_token(control)? == Some(b"[") {
            let mut code = Some(first);
            while let (Some(current), Some(width)) = (code, number(lexer.syntax_token(control)?)) {
                if spans.len() >= MAX_COMPOSITE_WIDTHS {
                    return Ok(());
                }
                spans.push((current, current, width));
                code = current.checked_add(1);
            }
        } else {
            lexer.position = position;
            let (Some(last), Some(width)) = (
                number(lexer.syntax_token(control)?),
                number(lexer.syntax_token(control)?),
            ) else {
                return Ok(());
            };
            if let Ok(last) = u16::try_from(last as i64) {
                if last >= first {
                    spans.push((first, last, width));
                }
            }
        }
    }
    Ok(())
}
