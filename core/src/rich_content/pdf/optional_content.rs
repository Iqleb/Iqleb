use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Visibility {
    Shown,
    Hidden,
    Unknown,
}

pub(super) struct OptionalContent<'a> {
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    readable: bool,
    base_off: bool,
    off: BTreeSet<ObjectId>,
    on: BTreeSet<ObjectId>,
    memo: BTreeMap<ObjectId, Visibility>,
    properties: PropertyNames,
}

type PropertyNames = CategoryCache<BTreeMap<String, ObjectId>>;

pub(super) struct PageLayers<'a, 'b> {
    content: &'b mut OptionalContent<'a>,
    resources: Option<&'a [u8]>,
    names: Option<Rc<BTreeMap<String, ObjectId>>>,
}

impl<'a> OptionalContent<'a> {
    pub(super) fn new(
        objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
        catalog: &'a [u8],
        control: &WorkControl,
    ) -> Result<Self, SafetyError> {
        let mut content = Self {
            objects,
            readable: true,
            base_off: false,
            off: BTreeSet::new(),
            on: BTreeSet::new(),
            memo: BTreeMap::new(),
            properties: PropertyNames::default(),
        };
        let Some(properties) = nested(objects, catalog, b"/OCProperties", control)? else {
            return Ok(content);
        };
        let Some(defaults) = nested(objects, properties, b"/D", control)? else {
            return Ok(content);
        };
        content.base_off = dictionary_entry(defaults, b"/BaseState", control)? == Some(b"/OFF");
        for (key, set) in [(&b"/OFF"[..], &mut content.off), (b"/ON", &mut content.on)] {
            if let Some(value) = dictionary_entry(defaults, key, control)? {
                content.readable &= value.starts_with(b"[") && collect_references(value, set);
            }
        }
        Ok(content)
    }

    pub(super) fn entry_visibility(
        &mut self,
        dict: &[u8],
        control: &WorkControl,
    ) -> Result<Visibility, SafetyError> {
        match dictionary_entry(dict, b"/OC", control)? {
            None => Ok(Visibility::Shown),
            Some(value) if value.first().is_some_and(u8::is_ascii_digit) => {
                match first_reference(value) {
                    Some(id) => self.visibility(id, control),
                    None => Ok(Visibility::Unknown),
                }
            }
            Some(_) => Ok(Visibility::Unknown),
        }
    }

    fn visibility(
        &mut self,
        id: ObjectId,
        control: &WorkControl,
    ) -> Result<Visibility, SafetyError> {
        if !self.readable {
            return Ok(Visibility::Unknown);
        }
        if let Some(known) = self.memo.get(&id) {
            return Ok(*known);
        }
        let visibility = self.evaluate(id, control)?;
        self.memo.insert(id, visibility);
        Ok(visibility)
    }

    fn evaluate(&self, id: ObjectId, control: &WorkControl) -> Result<Visibility, SafetyError> {
        let Some(object) = self.objects.get(&id) else {
            return Ok(Visibility::Unknown);
        };
        match object.kind {
            Some(b"/OCG") => Ok(self.group_visibility(id)),
            Some(b"/OCMD") => self.membership(object.dict, control),
            _ => Ok(Visibility::Unknown),
        }
    }

    fn group_off(&self, id: ObjectId) -> bool {
        self.off.contains(&id) || (self.base_off && !self.on.contains(&id))
    }

    fn group_visibility(&self, id: ObjectId) -> Visibility {
        if self.group_off(id) {
            Visibility::Hidden
        } else {
            Visibility::Shown
        }
    }

    fn membership(&self, dict: &[u8], control: &WorkControl) -> Result<Visibility, SafetyError> {
        if dictionary_entry(dict, b"/VE", control)?.is_some() {
            return Ok(Visibility::Unknown);
        }
        let policy = dictionary_entry(dict, b"/P", control)?.unwrap_or(b"/AnyOn");
        let mut groups = BTreeSet::new();
        if let Some(value) = dictionary_entry(dict, b"/OCGs", control)? {
            if !collect_references(value, &mut groups) {
                return Ok(Visibility::Unknown);
            }
        }
        let mut off = 0usize;
        for id in &groups {
            if self.objects.get(id).and_then(|object| object.kind) != Some(b"/OCG") {
                return Ok(Visibility::Unknown);
            }
            off += usize::from(self.group_off(*id));
        }
        let total = groups.len();
        let hidden = match policy {
            _ if total == 0 => false,
            b"/AllOn" => off > 0,
            b"/AnyOn" => off == total,
            b"/AnyOff" => off == 0,
            b"/AllOff" => off < total,
            _ => return Ok(Visibility::Unknown),
        };
        Ok(if hidden {
            Visibility::Hidden
        } else {
            Visibility::Shown
        })
    }
}

impl<'a, 'b> PageLayers<'a, 'b> {
    pub(super) fn new(content: &'b mut OptionalContent<'a>, resources: Option<&'a [u8]>) -> Self {
        Self {
            content,
            resources,
            names: None,
        }
    }

    pub(super) fn within(&mut self, resources: Option<&'a [u8]>) -> PageLayers<'a, '_> {
        PageLayers {
            content: &mut *self.content,
            resources,
            names: None,
        }
    }

    pub(super) fn entry_visibility(
        &mut self,
        dict: &[u8],
        control: &WorkControl,
    ) -> Result<Visibility, SafetyError> {
        self.content.entry_visibility(dict, control)
    }

    pub(super) fn property(
        &mut self,
        name: &str,
        budget: &mut PdfBudget<'_>,
        control: &WorkControl,
    ) -> Result<Visibility, SafetyError> {
        if self.names.is_none() {
            self.names = Some(
                property_names(
                    self.resources,
                    self.content.objects,
                    &self.content.properties,
                    budget,
                    control,
                )
                .unwrap_or_default(),
            );
        }
        let id = self.names.as_ref().and_then(|names| names.get(name));
        match id {
            Some(id) => self.content.visibility(*id, control),
            None => Ok(Visibility::Unknown),
        }
    }
}

fn nested<'a>(
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    dict: &'a [u8],
    key: &[u8],
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let Some(entry) = dictionary_entry(dict, key, control)? else {
        return Ok(None);
    };
    if entry.starts_with(b"<<") {
        return Ok(Some(entry));
    }
    Ok(first_reference(entry)
        .and_then(|id| objects.get(&id))
        .map(|object| object.dict))
}

fn property_names<'a>(
    resources: Option<&'a [u8]>,
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    cache: &PropertyNames,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Rc<BTreeMap<String, ObjectId>>, SafetyError> {
    let Some(dict) = resource_category(resources, b"/Properties", objects, control)? else {
        return Ok(Rc::default());
    };
    cache.get(dict, budget, || property_map(dict, control))
}

fn property_map(
    dict: &[u8],
    control: &WorkControl,
) -> Result<BTreeMap<String, ObjectId>, SafetyError> {
    #[cfg(test)]
    CATEGORY_BUILDS.set(CATEGORY_BUILDS.get() + 1);
    let mut names = BTreeMap::new();
    let mut lexer = Lexer {
        bytes: dict,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Ok(names);
    }
    while let Some(key) = lexer.syntax_token(control)?.filter(|key| *key != b">>") {
        lexer.skip_whitespace_and_comments(control)?;
        let start = lexer.position;
        lexer.skip_value(control, 0)?;
        let value = &dict[start..lexer.position];
        let name = key
            .strip_prefix(b"/")
            .and_then(|name| std::str::from_utf8(name).ok())
            .map(super::unescaped_name);
        if let (Some(name), true, Some(id)) = (
            name,
            value.first().is_some_and(u8::is_ascii_digit),
            first_reference(value),
        ) {
            names.entry(name).or_insert(id);
        }
    }
    Ok(names)
}

fn collect_references(value: &[u8], set: &mut BTreeSet<ObjectId>) -> bool {
    let mut words = value
        .split(|byte| byte.is_ascii_whitespace() || matches!(byte, b'[' | b']'))
        .filter(|word| !word.is_empty());
    while let Some(number) = words.next() {
        let (Some(number), Some(generation), Some(b"R")) = (
            parse_u32(number),
            words.next().and_then(parse_u16),
            words.next(),
        ) else {
            return false;
        };
        set.insert(ObjectId { number, generation });
    }
    true
}
