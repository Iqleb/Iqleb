use super::super::symbol_fonts;
use super::*;

impl ShapeReader<'_> {
    pub(super) fn text_body(
        &mut self,
        body: &Node,
        chain: &[&LevelStyles],
        inherited: BodyProps,
    ) -> Result<TextBody, SafetyError> {
        let colors = &self.scope.colors;
        let own = list_styles(body.child("lstStyle"), colors);
        let mut numbering = Numbering::default();
        let paragraphs = body
            .all("p")
            .map(|paragraph| {
                let properties = paragraph.child("pPr");
                let level = properties
                    .and_then(|properties| properties.int("lvl"))
                    .and_then(|level| u8::try_from(level).ok())
                    .unwrap_or(0)
                    .min(LEVELS as u8 - 1);
                let mut props = LevelProps::default();
                for styles in chain.iter().copied().chain(std::iter::once(&own)) {
                    props.merge(&styles[usize::from(level)]);
                }
                if let Some(properties) = properties {
                    props.merge(&level_props(properties, colors));
                }
                if let (Some(StyleBullet::Character(marker)), Some(Some(font))) =
                    (&mut props.bullet, &props.bullet_font)
                {
                    *marker = symbol_fonts::marker_in_font(font, marker).into();
                }
                self.paragraph(paragraph, level, props, &mut numbering)
            })
            .collect::<Result<_, _>>()?;
        let mut properties = inherited;
        properties.merge(&BodyProps::of(body.child("bodyPr")));
        Ok(TextBody {
            paragraphs,
            autofit: autofit(body.child("bodyPr")),
            insets: properties.insets(),
            anchor: properties.anchor(),
            rotation_60000ths: body
                .child("bodyPr")
                .and_then(|properties| properties.int("rot"))
                .map_or(0, |rotation| {
                    rotation.rem_euclid(i64::from(FULL_TURN_60000THS)) as u32
                }),
        })
    }

    fn paragraph(
        &mut self,
        node: &Node,
        level: u8,
        props: LevelProps,
        numbering: &mut Numbering,
    ) -> Result<SlideParagraph, SafetyError> {
        let colors = &self.scope.colors;
        let right_to_left = props.right_to_left.unwrap_or(false);
        let alignment = match props.align.as_deref() {
            Some("ctr") => ParagraphAlignment::Center,
            Some("just" | "dist" | "justLow" | "thaiDist") => ParagraphAlignment::Justify,
            Some("r") if !right_to_left => ParagraphAlignment::End,
            Some("l") if right_to_left => ParagraphAlignment::End,
            _ => ParagraphAlignment::Start,
        };
        let mut runs = Vec::new();
        let mut run_details = Vec::new();
        for child in node.elements() {
            let number = self
                .page_number
                .filter(|_| child.name == "fld" && child.attr("type") == Some("slidenum"));
            let text = match child.name.as_str() {
                "fld" if number.is_some() => number.unwrap_or_default().to_string(),
                "r" | "fld" => child
                    .child("t")
                    .map_or_else(String::new, |text| text.text.clone()),
                "br" => "\n".to_owned(),
                _ => continue,
            };
            let mut run = props.run.clone();
            let own = child.child("rPr");
            if let Some(own) = own {
                run.merge(&run_props(own, colors));
            }
            let link = own
                .and_then(|own| own.child("hlinkClick"))
                .and_then(|click| click.relationship("id"))
                .filter(|id| self.package.relationships.kind(self.part, id) == Some("hyperlink"))
                .and_then(|id| self.package.relationships.get(self.part, id))
                .map(|target| target.target.clone())
                .filter(|target| !target.is_empty())
                .map(|target| super::super::Link {
                    target,
                    title: None,
                });
            let shared = [
                &run.latin,
                &run.east_asian,
                &run.complex_script,
                &run.language,
            ];
            self.package
                .hold_styled_text(shared.into_iter().flatten().map(|text| text.len()).sum())?;
            self.package
                .hold_styled_text(link.as_ref().map_or(0, |link| link.target.len()))?;
            runs.push(Run {
                text,
                style: TextStyle {
                    name: None,
                    bold: run.bold.unwrap_or(false),
                    italic: run.italic.unwrap_or(false),
                    underline: run.underline.unwrap_or(false),
                    strikethrough: run.strikethrough.unwrap_or(false),
                    font_family: run.latin.as_deref().map(str::to_owned),
                    font_size_half_points: run.size_half_points,
                    color: run.color,
                    direction: None,
                },
                link,
                image: None,
            });
            run_details.push(RunDetail {
                language: run.language.as_deref().map(str::to_owned),
                east_asian_font: run.east_asian.as_deref().map(str::to_owned),
                complex_script_font: run.complex_script.as_deref().map(str::to_owned),
                baseline_thousandths: run.baseline.unwrap_or(0),
            });
        }
        self.package.hold_styled_text(match &props.bullet {
            Some(StyleBullet::Character(marker)) => marker.len().saturating_mul(2),
            Some(StyleBullet::AutoNumber { scheme, .. }) => scheme.len(),
            Some(StyleBullet::None) | None => 0,
        })?;
        let bullet = props.bullet.map(StyleBullet::model).unwrap_or_default();
        let list = if runs.iter().all(|run| run.text.is_empty()) {
            None
        } else {
            numbering.item(level, &bullet)
        };
        Ok(SlideParagraph {
            paragraph: Paragraph {
                style: ParagraphStyle {
                    name: None,
                    heading: None,
                    alignment,
                    direction: if right_to_left {
                        TextDirection::RightToLeft
                    } else {
                        TextDirection::LeftToRight
                    },
                },
                runs,
                list,
                continues_item: None,
            },
            level,
            margin_left_emu: props.margin_left_emu,
            indent_emu: props.indent_emu,
            bullet,
            spacing: props.spacing,
            run_details,
            tab_stops: props.tabs.unwrap_or_default(),
        })
    }
}

fn autofit(body: Option<&Node>) -> AutoFit {
    let Some(body) = body else {
        return AutoFit::Unspecified;
    };
    body.elements()
        .find_map(|child| match child.name.as_str() {
            "noAutofit" => Some(AutoFit::None),
            "spAutoFit" => Some(AutoFit::ResizeShape),
            "normAutofit" => Some(AutoFit::ShrinkText {
                font_scale_thousandths: child
                    .int("fontScale")
                    .and_then(|value| u32::try_from(value).ok()),
                line_spacing_reduction_thousandths: child
                    .int("lnSpcReduction")
                    .and_then(|value| u32::try_from(value).ok()),
            }),
            _ => None,
        })
        .unwrap_or(AutoFit::Unspecified)
}

#[derive(Default)]
struct Numbering {
    counters: Vec<(u8, String, u32)>,
}

impl Numbering {
    fn item(&mut self, level: u8, bullet: &Bullet) -> Option<ListItem> {
        self.counters.retain(|(counted, _, _)| *counted <= level);
        let previous = self
            .counters
            .iter()
            .position(|(counted, _, _)| *counted == level)
            .map(|index| self.counters.remove(index));
        match bullet {
            Bullet::None => None,
            Bullet::Character(marker) => Some(ListItem {
                level,
                number: None,
                marker: marker.clone(),
            }),
            Bullet::AutoNumber { scheme, start_at } => {
                let number = match previous {
                    Some((_, counted, number)) if &counted == scheme => number.saturating_add(1),
                    _ => *start_at,
                };
                self.counters.push((level, scheme.clone(), number));
                Some(ListItem {
                    level,
                    number: Some(number),
                    marker: number_marker(scheme, number),
                })
            }
        }
    }
}

fn number_marker(scheme: &str, number: u32) -> String {
    let (body, suffix) = ["Period", "ParenR", "ParenBoth", "Plain", "Minus"]
        .iter()
        .find_map(|suffix| scheme.strip_suffix(suffix).map(|body| (body, *suffix)))
        .unwrap_or((scheme, "Period"));
    let value = match body {
        "romanUc" => roman(number),
        "romanLc" => roman(number).to_lowercase(),
        "alphaUc" => alpha(number),
        "alphaLc" => alpha(number).to_lowercase(),
        _ => number.to_string(),
    };
    match suffix {
        "ParenR" => format!("{value})"),
        "ParenBoth" => format!("({value})"),
        "Plain" => value,
        "Minus" => format!("- {value} -"),
        _ => format!("{value}."),
    }
}

fn roman(mut number: u32) -> String {
    const NUMERALS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut output = String::new();
    for (value, numeral) in NUMERALS {
        while number >= value && output.len() < 64 {
            output.push_str(numeral);
            number -= value;
        }
    }
    output
}

fn alpha(number: u32) -> String {
    let letter = char::from(b'A' + ((number.max(1) - 1) % 26) as u8);
    letter
        .to_string()
        .repeat(((number.max(1) - 1) / 26 + 1).min(64) as usize)
}
