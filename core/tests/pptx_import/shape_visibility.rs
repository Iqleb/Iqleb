use iqleb_core::rich_content::{ObjectContent, SlideObject};

use super::support::*;

fn shape(id: u32, name: &str, hidden: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}" {hidden}/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm></p:spPr></p:sp>"#
    )
}

fn names(shapes: &str) -> Vec<String> {
    fn walk(object: &SlideObject, names: &mut Vec<String>) {
        names.extend(object.name.clone());
        if let ObjectContent::Group(children) = &object.content {
            children.iter().for_each(|child| walk(child, names));
        }
    }
    let presentation = read_parts(&deck_with_slide("", shapes));
    let mut names = Vec::new();
    objects(&presentation, 0)
        .into_iter()
        .for_each(|object| walk(object, &mut names));
    names
}

#[test]
fn hidden_shapes_pictures_and_frames_are_left_out() {
    let picture = r#"<p:pic><p:nvPicPr><p:cNvPr id="4" name="picture" hidden="true"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill/><p:spPr/></p:pic>"#;
    let frame = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="5" name="frame" hidden="1"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr></p:graphicFrame>"#;
    let shapes = format!(
        "{}{}{picture}{frame}",
        shape(2, "shown", "hidden=\"0\""),
        shape(3, "secret", "hidden=\"1\"")
    );
    assert_eq!(names(&shapes), ["shown"]);
}

#[test]
fn a_hidden_group_is_left_out_with_its_children() {
    let group = |name: &str, hidden: &str, children: &str| {
        format!(
            r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="6" name="{name}" {hidden}/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{children}</p:grpSp>"#
        )
    };
    let shapes = format!(
        "{}{}",
        group("gone", "hidden=\"1\"", &shape(7, "inside", "")),
        group(
            "kept",
            "",
            &format!(
                "{}{}",
                shape(8, "child", ""),
                shape(9, "secret", "hidden=\"1\"")
            )
        )
    );
    assert_eq!(names(&shapes), ["kept", "child"]);
}

#[test]
fn a_hidden_3d_model_leaves_no_placeholder() {
    let model = |hidden: &str| {
        format!(
            r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:am3d="http://schemas.microsoft.com/office/drawing/2017/model3d"><mc:Choice Requires="am3d"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="model" {hidden}/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><am3d:model3d/></p:graphicFrame></mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>"#,
            shape(3, "model", hidden)
        )
    };
    let count = |hidden: &str| objects(&read_parts(&deck_with_slide("", &model(hidden))), 0).len();
    assert_eq!((count("hidden=\"1\""), count("")), (0, 1));
}
