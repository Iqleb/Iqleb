use super::super::{PathCommand, PathPoint, ShapePath};

fn point(point: PathPoint) -> String {
    format!("<a:pt x=\"{}\" y=\"{}\"/>", point.x, point.y)
}

pub(super) fn custom(path: &ShapePath) -> String {
    let mut xml = String::from(
        "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst>",
    );
    xml.push_str(&format!(
        "<a:path w=\"{}\" h=\"{}\">",
        path.width, path.height
    ));
    for command in &path.commands {
        match command {
            PathCommand::Move(to) => xml.push_str(&format!("<a:moveTo>{}</a:moveTo>", point(*to))),
            PathCommand::Line(to) => xml.push_str(&format!("<a:lnTo>{}</a:lnTo>", point(*to))),
            PathCommand::Cubic(a, b, to) => xml.push_str(&format!(
                "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                point(*a),
                point(*b),
                point(*to)
            )),
            PathCommand::Close => xml.push_str("<a:close/>"),
        }
    }
    xml.push_str("</a:path></a:pathLst></a:custGeom>");
    xml
}
