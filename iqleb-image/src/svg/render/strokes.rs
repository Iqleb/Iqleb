use std::collections::HashSet;

use tiny_skia::{PathSegment, Rect};

use super::meter::Stop;

const CURVE_LIMIT: f32 = 4e18;

pub fn check(tree: &usvg::Tree) -> Result<(), Stop> {
    check_group(tree.root(), &mut HashSet::new())
}

fn check_group(group: &usvg::Group, seen: &mut HashSet<*const usvg::Group>) -> Result<(), Stop> {
    let mut mask = group.mask();
    while let Some(element) = mask.filter(|element| seen.insert(element.root())) {
        check_group(element.root(), seen)?;
        mask = element.mask();
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => check_group(group, seen)?,
            usvg::Node::Path(path) => {
                check_paint(path.fill().map(usvg::Fill::paint), seen)?;
                check_paint(path.stroke().map(usvg::Stroke::paint), seen)?;
                check_curves(path)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_paint(
    paint: Option<&usvg::Paint>,
    seen: &mut HashSet<*const usvg::Group>,
) -> Result<(), Stop> {
    match paint {
        Some(usvg::Paint::Pattern(pattern)) if seen.insert(pattern.root()) => {
            check_group(pattern.root(), seen)
        }
        _ => Ok(()),
    }
}

fn check_curves(path: &usvg::Path) -> Result<(), Stop> {
    let bounds = path.data().bounds();
    let placed = bounds.transform(path.abs_transform());
    let is_curve = |segment| matches!(segment, PathSegment::QuadTo(..));
    if path.stroke().is_none()
        || is_near(bounds) && placed.is_some_and(is_near)
        || !path.data().segments().any(is_curve)
    {
        return Ok(());
    }
    Err(Stop::Reach)
}

fn is_near(rect: Rect) -> bool {
    [rect.left(), rect.top(), rect.right(), rect.bottom()]
        .iter()
        .all(|side| side.abs() <= CURVE_LIMIT)
}
