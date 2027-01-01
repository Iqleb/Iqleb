use super::support::{
    document, line, links, plain, rect_text, span, texts, uri_annotation, EXAMPLE,
};

const FIRST: &str = "Visit the site now";
const SECOND: &str = "and more words here";

fn quad(rect: [f64; 4]) -> String {
    format!(
        "{} {} {} {} {} {} {} {}",
        rect[0], rect[3], rect[2], rect[3], rect[0], rect[1], rect[2], rect[1]
    )
}

fn quad_annotation(rect: [f64; 4], quads: &str, uri: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /QuadPoints [{quads}] /A << /S /URI /URI ({uri}) >> >>",
        rect_text(rect)
    )
}

fn wrapped_content() -> String {
    format!("{}{}", line(700, FIRST), line(686, SECOND))
}

fn bounding(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

#[test]
fn a_wrapped_link_covers_only_the_quads() {
    let (first, second) = (span(700, 10, 18), span(686, 0, 8));
    let quads = format!("{} {}", quad(first), quad(second));
    let bytes = plain(
        &wrapped_content(),
        &[quad_annotation(bounding(first, second), &quads, EXAMPLE)],
    );

    let document = document(&bytes);

    assert_eq!(
        links(&document),
        [
            ("site now".to_owned(), EXAMPLE.to_owned()),
            ("and more".to_owned(), EXAMPLE.to_owned()),
        ]
    );
    assert_eq!(texts(&document), [FIRST, SECOND]);
}

#[test]
fn a_bounding_rectangle_alone_still_links_whole_lines() {
    let bounds = bounding(span(700, 10, 18), span(686, 0, 8));
    let bytes = plain(&wrapped_content(), &[uri_annotation(bounds, EXAMPLE)]);

    let linked: Vec<String> = links(&document(&bytes)).into_iter().map(|l| l.0).collect();

    assert_eq!(linked, [FIRST, SECOND]);
}

#[test]
fn quad_corners_in_any_order_give_the_same_box() {
    let rect = span(700, 10, 18);
    let (l, b, r, t) = (rect[0], rect[1], rect[2], rect[3]);
    let shuffled = format!("{r} {b} {l} {t} {r} {t} {l} {b}");
    let bytes = plain(
        &line(700, FIRST),
        &[quad_annotation(rect, &shuffled, EXAMPLE)],
    );

    assert_eq!(
        links(&document(&bytes)),
        [("site now".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn malformed_quad_points_fall_back_to_the_rectangle() {
    let rect = span(700, 10, 14);
    let quads = quad(span(700, 0, 5));
    for bad in [
        format!("{quads} 1"),
        String::new(),
        format!("{quads} x"),
        format!("{} 1e999", &quads[..quads.len() - 2]),
    ] {
        let bytes = plain(&line(700, FIRST), &[quad_annotation(rect, &bad, EXAMPLE)]);

        assert_eq!(
            links(&document(&bytes)),
            [("site".to_owned(), EXAMPLE.to_owned())],
            "quads: {bad:?}"
        );
    }
}

#[test]
fn more_quads_than_the_limit_fall_back_to_the_rectangle() {
    let rect = span(700, 10, 14);
    let quads = vec![quad(span(700, 0, 5)); 513].join(" ");
    let bytes = plain(&line(700, FIRST), &[quad_annotation(rect, &quads, EXAMPLE)]);

    assert_eq!(
        links(&document(&bytes)),
        [("site".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn quads_share_the_page_rectangle_limit() {
    let quads = vec![quad(span(700, 0, 5)); 512].join(" ");
    let annotations = [
        quad_annotation(span(700, 0, 5), &quads, EXAMPLE),
        uri_annotation(span(700, 10, 14), "https://example.com/late"),
    ];

    let document = document(&plain(&line(700, FIRST), &annotations));

    assert_eq!(links(&document), [("Visit".to_owned(), EXAMPLE.to_owned())]);
}
