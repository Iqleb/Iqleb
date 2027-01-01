use super::*;

const DATA: [&str; 7] = [
    "M0 0 L9 1 8 2 7 3 H4 V5 l1 1 h2 v3 Z",
    "M0 0 C1 1 2 2 3 3 S4 4 5 5 c1 1 2 2 3 3 s1 1 2 2",
    "M0 0 Q1 1 2 2 T3 3 q1 1 2 2 t1 1",
    "M0 0 A5 5 0 1 1 9 9 a3 7 30 0 1 5 5",
    "M1,2-3,4L5-6.5.5",
    "M0 0 L1 1 x L2 2",
    "M0 0 l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z l1 1z",
];

fn drawing(data: &str, uses: usize) -> String {
    let long = std::iter::repeat_n(data, 40).collect::<Vec<_>>().join(" ");
    let uses = "<use href=\"#g\"/>".repeat(uses);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"><defs>\
<path id=\"p\" d=\"{long}\"/><polygon id=\"o\" points=\"0,0 1-1 2 2 9 9\"/>\
<g id=\"g\"><use href=\"#p\"/><use href=\"#o\"/></g></defs>{uses}</svg>"
    )
}

fn built(group: &usvg::Group) -> u64 {
    let children = group.children().iter().map(|node| match node {
        usvg::Node::Group(group) => built(group),
        usvg::Node::Path(path) => {
            let data = path.data();
            size_of::<usvg::Path>() as u64
                + data.points().len() as u64 * POINT_BYTES
                + data.len() as u64
        }
        _ => 0,
    });
    children.sum::<u64>() + GROUP_BYTES
}

fn held(text: &str) -> u64 {
    held_bytes(&Document::parse(text).unwrap()).0
}

#[test]
fn the_count_covers_what_the_library_builds() {
    for data in DATA {
        let text = drawing(data, 20);
        let tree = usvg::Tree::from_str(
            &text,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .unwrap();
        let (built, held) = (built(tree.root()), held(&text));
        assert!(built > 0 && held >= built, "{data}: {held} for {built}");
        assert!(held <= 4 * built, "{data}: {held} for {built}");
    }
}

#[test]
fn the_count_covers_groups() {
    let uses = "<use href=\"#g\"/>".repeat(20);
    let text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"><g id=\"g\"/>{uses}</svg>"
    );
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(&text, &options, &usvg::Resolvers::default()).unwrap();
    let hidden = text.replace(&uses, &format!("<defs>{uses}</defs>"));
    assert!(held(&text) - held(&hidden) >= built(tree.root()));
}

#[test]
fn the_count_follows_the_drawing_size() {
    let count = |uses| held(&drawing(DATA[1], uses)) - held(&drawing(DATA[1], 0));
    assert_eq!(count(80), 8 * count(10));
}

#[test]
fn a_drawing_past_the_limit_is_refused_for_memory() {
    let text = drawing(DATA[0], 10);
    let document = Document::parse(&text).unwrap();
    let needed = held_bytes(&document).0;
    assert!(check(&document, "a.svg", needed).is_ok());
    assert!(matches!(
        check(&document, "a.svg", needed - 1),
        Err(ImageError::NeedsMemory { .. })
    ));
}

#[test]
fn every_drawing_is_counted() {
    let text = "<svg xmlns=\"http://www.w3.org/2000/svg\"><g id=\"a\"><use href=\"#b\"/></g>\
<g id=\"b\"><use href=\"#a\"/></g></svg>";
    assert!((1..10_000).contains(&held(text)));
}

fn shown(text: &str) -> u64 {
    held(text) - held(&drawing(DATA[0], 0))
}

#[test]
fn only_what_is_drawn_counts_as_a_shape() {
    let once = shown(&drawing(DATA[0], 1));
    let hidden = drawing(DATA[0], 1).replace(
        "<use href=\"#g\"/></svg>",
        "<defs><use href=\"#g\"/></defs></svg>",
    );
    assert!(once > 2000 && shown(&hidden) < once / 2, "{once}");
    assert!(shown(&hidden) > 4 * NODE_BYTES);
}

#[test]
fn a_definition_counts_what_it_holds() {
    for name in ["clipPath", "mask", "pattern", "marker"] {
        let uses = "<use href=\"#g\"/>".repeat(10);
        let text = drawing(DATA[0], 10).replace(&uses, &format!("<{name}>{uses}</{name}>"));
        assert!(shown(&text) >= shown(&drawing(DATA[0], 10)), "{name}");
    }
}

#[test]
fn attributes_are_read_as_the_library_reads_them() {
    let plain = shown(&drawing(DATA[0], 10));
    for (from, to) in [
        (
            "<path id=\"p\"",
            "<path id=\"p\" xmlns:x=\"urn:x\" x:d=\"\"",
        ),
        (
            "<use href=\"#p\"",
            "<use xmlns:x=\"urn:x\" xmlns:l=\"http://www.w3.org/1999/xlink\" x:href=\"#o\" l:href=\"#p\"",
        ),
        (
            "<use href=\"#p\"",
            "<use display=\"none\" style=\"display:inline\" href=\" #p \"",
        ),
        (
            "<use href=\"#p\"",
            "<use xmlns:l=\"http://www.w3.org/1999/xlink\" l:href=\"#p\"",
        ),
    ] {
        let text = drawing(DATA[0], 10).replace(from, to);
        assert_ne!(text, drawing(DATA[0], 10));
        assert!(shown(&text) >= plain, "{to}");
    }
}

#[test]
fn the_reader_refuses_a_drawing_past_the_limit() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.svg");
    std::fs::write(&file, drawing(DATA[0], 10)).unwrap();
    assert!(super::super::header_path(&file).is_ok());
    super::super::LOWERED_DRAWING_BYTES.set(Some(1000));
    let refused = super::super::header_path(&file);
    super::super::LOWERED_DRAWING_BYTES.set(None);
    assert!(matches!(refused, Err(ImageError::NeedsMemory { .. })));
}
