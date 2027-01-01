use super::*;

const DRAWN: [&str; 6] = ["sp", "cxnSp", "pic", "graphicFrame", "grpSp", "contentPart"];
const BYTES_PER_UNIT: usize = 16;
pub(crate) const INHERITED_SHAPES: &str = "master and layout shapes";

#[derive(Clone, Debug)]
pub(super) struct Decoration {
    part: String,
    tree: Arc<Node>,
    weight: u64,
}

impl Decoration {
    pub(super) fn of(part: &str, root: &Node) -> Option<Self> {
        let mut tree = root.path(&["cSld", "spTree"])?.clone();
        prune(&mut tree);
        tree.children.retain(|child| {
            child
                .resolved()
                .any(|node| DRAWN.contains(&node.name.as_str()))
        });
        (!tree.children.is_empty()).then(|| Self {
            part: part.to_owned(),
            weight: tree.weight(BYTES_PER_UNIT),
            tree: Arc::new(tree),
        })
    }
}

impl Deck {
    pub(super) fn inherited_objects(
        &mut self,
        package: &mut Package,
        scope: &Scope,
        number: u32,
        control: &WorkControl,
    ) -> Result<Vec<SlideObject>, SafetyError> {
        let mut objects = Vec::new();
        for decoration in &scope.decorations {
            self.inherited_weight = self.inherited_weight.saturating_add(decoration.weight);
            if self.inherited_weight > MAX_TREE_NODES {
                self.diagnostics.record(
                    Some(number),
                    &decoration.part,
                    INHERITED_SHAPES,
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    "their repeats over the slides pass the bound, so they are left out",
                );
                break;
            }
            let mut reader = ShapeReader {
                package: &mut *package,
                media: &mut self.media,
                diagnostics: &mut self.diagnostics,
                control,
                part: &decoration.part,
                slide: Some(number),
                page_number: Some(
                    self.first_slide_number
                        .saturating_add(i64::from(number) - 1),
                ),
                scope,
            };
            objects.extend(reader.objects(&decoration.tree, &Transform::IDENTITY, 0)?);
        }
        objects.iter_mut().for_each(forget_identity);
        Ok(objects)
    }
}

fn prune(node: &mut Node) {
    node.children.retain_mut(|child| {
        let hidden = child
            .elements()
            .find(|part| part.name.starts_with("nv"))
            .and_then(|part| part.child("cNvPr"))
            .and_then(|properties| properties.flag("hidden"));
        if hidden == Some(true) || Placeholder::of(child).is_some() {
            return false;
        }
        prune(child);
        true
    });
}

fn forget_identity(object: &mut SlideObject) {
    object.id = None;
    if let ObjectContent::Group(children) = &mut object.content {
        children.iter_mut().for_each(forget_identity);
    }
}
