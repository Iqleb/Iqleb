use iqleb_core::rich_content::Bullet;

use super::support::*;

#[test]
fn a_symbol_font_bullet_is_read_as_the_character_the_font_shows() {
    let level = |number: u8, font: &str| {
        format!("<text:list-level-style-bullet text:level=\"{number}\" text:bullet-char=\"\u{f0a7}\"><style:text-properties {font}/></text:list-level-style-bullet>")
    };
    let automatic = format!(
        "<text:list-style style:name=\"L1\">{}{}{}</text:list-style>",
        level(1, "fo:font-family=\"Wingdings\""),
        level(2, "style:font-name=\"Wingdings\""),
        level(3, "fo:font-family=\"Arial\""),
    );
    let item =
        |inner: &str| format!("<text:list-item><text:p>item</text:p>{inner}</text:list-item>");
    let nested = format!("<text:list>{}</text:list>", item(""));
    let second = format!("<text:list>{}</text:list>", item(&nested));
    let list = format!(
        "<text:list text:style-name=\"L1\">{}</text:list>",
        item(&second)
    );
    let deck = read_with(
        &automatic,
        &page("A", &text_box("1cm", "1cm", "10cm", "4cm", &list)),
    );
    let markers: Vec<_> = shape_text(objects(&deck, 0)[0])
        .iter()
        .map(|paragraph| paragraph.bullet.clone())
        .collect();
    let character = |marker: &str| Bullet::Character(marker.to_owned());
    assert_eq!(
        markers,
        [
            character("\u{25aa}"),
            character("\u{25aa}"),
            character("\u{f0a7}")
        ]
    );
}

#[test]
fn a_font_face_alias_on_a_bullet_resolves_to_its_family() {
    let automatic = "<text:list-style style:name=\"L1\"><text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"\u{f0a7}\"><style:text-properties style:font-name=\"Wingdings1\"/></text:list-level-style-bullet></text:list-style>";
    let content = content(
        automatic,
        &page(
            "A",
            &text_box(
                "1cm",
                "1cm",
                "10cm",
                "4cm",
                "<text:list text:style-name=\"L1\"><text:list-item><text:p>item</text:p></text:list-item></text:list>",
            ),
        ),
    )
    .replacen(
        "<office:automatic-styles>",
        "<office:font-face-decls><style:font-face style:name=\"Wingdings1\" svg:font-family=\"Wingdings\"/></office:font-face-decls><office:automatic-styles>",
        1,
    );
    let mut odp = Odp::slides("");
    odp.content = content;
    let deck = odp.read().expect("read odp");
    assert_eq!(
        shape_text(objects(&deck, 0)[0])[0].bullet,
        Bullet::Character("\u{25aa}".to_owned())
    );
}
