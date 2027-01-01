use super::*;

const MAX_STRUCTURE_NODES: usize = 20_000;
const MAX_STRUCTURE_DEPTH: usize = 32;
const LAST_LIST_LEVEL: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::rich_content::pdf) enum Role {
    Heading(u8),
    Label,
    Item,
}

#[derive(Clone, Copy)]
pub(in crate::rich_content::pdf) struct Tag {
    pub(in crate::rich_content::pdf) role: Role,
    pub(in crate::rich_content::pdf) level: u8,
    pub(in crate::rich_content::pdf) group: u32,
}

#[derive(Default)]
pub(in crate::rich_content::pdf) struct Tags(BTreeMap<(ObjectId, u32), Tag>);

impl Tags {
    pub(in crate::rich_content::pdf) fn get(&self, page: ObjectId, mcid: u32) -> Option<Tag> {
        self.0.get(&(page, mcid)).copied()
    }

    pub(in crate::rich_content::pdf) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Copy, Default)]
struct Context {
    heading: Option<(u8, u32)>,
    item: Option<u32>,
    lists: u8,
    label: bool,
}

enum Kid<'a> {
    Mcid(u32),
    Dict(&'a [u8]),
    Reference(ObjectId),
}

struct Walk<'a, 'c> {
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    control: &'c WorkControl,
    seen: BTreeSet<ObjectId>,
    nodes: u32,
    tags: BTreeMap<(ObjectId, u32), Tag>,
}

pub(in crate::rich_content::pdf) fn read_tags<'a>(
    catalog: &RawObject<'a>,
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    control: &WorkControl,
) -> Result<Tags, SafetyError> {
    let Some(root) = dictionary_entry(catalog.dict, b"/StructTreeRoot", control)? else {
        return Ok(Tags::default());
    };
    let mut walk = Walk {
        objects,
        control,
        seen: BTreeSet::new(),
        nodes: 0,
        tags: BTreeMap::new(),
    };
    let kid = first_reference(root)
        .filter(|_| !root.starts_with(b"<<"))
        .map_or(Kid::Dict(root), Kid::Reference);
    match walk.node(kid, None, Context::default(), 0) {
        Ok(()) => Ok(Tags(walk.tags)),
        Err(error)
            if matches!(
                error.code(),
                SafetyCode::Malformed
                    | SafetyCode::UnsupportedContent
                    | SafetyCode::UnsupportedFeature
            ) =>
        {
            Ok(Tags::default())
        }
        Err(error) => Err(error),
    }
}

impl<'a> Walk<'a, '_> {
    fn node(
        &mut self,
        kid: Kid<'a>,
        page: Option<ObjectId>,
        context: Context,
        depth: usize,
    ) -> Result<(), SafetyError> {
        self.control.checkpoint()?;
        let dict = match kid {
            Kid::Mcid(mcid) => {
                if let (Some(page), Some(tag)) = (page, self.tag(context)) {
                    self.tags.entry((page, mcid)).or_insert(tag);
                }
                return Ok(());
            }
            Kid::Reference(id) => {
                if !self.seen.insert(id) {
                    return Err(malformed("cyclic structure tree"));
                }
                self.objects
                    .get(&id)
                    .ok_or_else(|| malformed("structure element is missing"))?
                    .dict
            }
            Kid::Dict(dict) => dict,
        };
        self.nodes += 1;
        if self.nodes as usize > MAX_STRUCTURE_NODES || depth > MAX_STRUCTURE_DEPTH {
            return Err(malformed("structure tree is too large"));
        }
        let page = dictionary_entry(dict, b"/Pg", self.control)?
            .and_then(first_reference)
            .or(page);
        let role = dictionary_entry(dict, b"/S", self.control)?;
        let context = role.map_or(context, |role| self.entered(role, context));
        if role.is_none() && depth > 0 {
            return match dictionary_integer(dict, b"/MCID", self.control)? {
                Some(mcid) => {
                    let mcid = u32::try_from(mcid).map_err(|_| malformed("bad MCID"))?;
                    self.node(Kid::Mcid(mcid), page, context, depth)
                }
                None => Ok(()),
            };
        }
        let Some(kids) = dictionary_entry(dict, b"/K", self.control)? else {
            return Ok(());
        };
        for child in self.kids(kids)? {
            self.node(child, page, context, depth + 1)?;
        }
        Ok(())
    }

    fn entered(&mut self, role: &[u8], mut context: Context) -> Context {
        match role {
            b"/H" => context.heading = context.heading.or(Some((1, self.nodes))),
            [b'/', b'H', digit @ b'1'..=b'6'] => {
                context.heading = context.heading.or(Some((digit - b'0', self.nodes)));
            }
            b"/L" => context.lists = context.lists.saturating_add(1),
            b"/LI" => context.item = Some(self.nodes),
            b"/Lbl" => context.label = true,
            _ => {}
        }
        context
    }

    fn tag(&self, context: Context) -> Option<Tag> {
        if let Some((level, group)) = context.heading {
            return Some(Tag {
                role: Role::Heading(level),
                level,
                group,
            });
        }
        let group = context.item?;
        Some(Tag {
            role: if context.label {
                Role::Label
            } else {
                Role::Item
            },
            level: context.lists.saturating_sub(1).min(LAST_LIST_LEVEL),
            group,
        })
    }

    fn kids(&self, value: &'a [u8]) -> Result<Vec<Kid<'a>>, SafetyError> {
        let mut lexer = Lexer {
            bytes: value,
            position: 0,
        };
        let mut kids = Vec::new();
        while let Some(token) = lexer.syntax_token(self.control)? {
            if kids.len() >= MAX_STRUCTURE_NODES {
                return Err(malformed("structure element has too many kids"));
            }
            match token {
                b"[" | b"]" => {}
                b"<<" => {
                    let start = lexer.position - 2;
                    let mut open = 1;
                    while open > 0 {
                        match lexer.syntax_token(self.control)? {
                            Some(b"<<") => open += 1,
                            Some(b">>") => open -= 1,
                            Some(_) => {}
                            None => return Err(malformed("unterminated structure dictionary")),
                        }
                    }
                    kids.push(Kid::Dict(&value[start..lexer.position]));
                }
                number => {
                    let number = parse_u32(number)
                        .ok_or_else(|| malformed("structure kid is not an integer or reference"))?;
                    let resume = lexer.position;
                    let generation = lexer.syntax_token(self.control)?.and_then(parse_u16);
                    match (generation, lexer.syntax_token(self.control)?) {
                        (Some(generation), Some(b"R")) => {
                            kids.push(Kid::Reference(ObjectId { number, generation }));
                        }
                        _ => {
                            lexer.position = resume;
                            kids.push(Kid::Mcid(number));
                        }
                    }
                }
            }
        }
        Ok(kids)
    }
}
