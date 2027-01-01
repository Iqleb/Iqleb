use super::support::{
    all_text, blocks, count, diagnostic, document, paragraphs, tables, text, texts,
};
use iqleb_core::rich_content::{Document, DocumentBlock, HeadingLevel, TextDirection};

fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/html")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn load(name: &str) -> Document {
    document(fixture(name))
}

#[test]
fn a_news_article_reads_in_order_without_active_content() {
    let doc = load("news-article.html");
    assert_eq!(
        doc.metadata.title.as_deref(),
        Some("Council approves new riverside park | Daily Ledger")
    );
    assert_eq!(doc.metadata.authors, ["Maria Okafor"]);
    assert_eq!(doc.metadata.keywords, ["council", "parks", "budget"]);
    assert_eq!(doc.metadata.language.as_deref(), Some("en"));
    let texts = texts(&doc);
    let position = |needle: &str| {
        texts
            .iter()
            .position(|text| text.contains(needle))
            .unwrap_or_else(|| panic!("missing {needle}: {texts:?}"))
    };
    let order = [
        "Daily Ledger",
        "News",
        "Council approves new riverside park",
        "By Maria Okafor · 20 October 2026",
        "An artist",
        "7–2",
        "Jamal Rahman",
        "We have waited long enough",
        "What the park will include",
        "A 2 km riverside path",
        "Two playgrounds",
        "one for toddlers",
        "A community garden",
        "full budget",
        "Email",
        "© 2026 Daily Ledger",
    ];
    let positions: Vec<_> = order.iter().map(|needle| position(needle)).collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] <= pair[1]),
        "{positions:?}"
    );
    let joined = texts.join("\n");
    for forbidden in ["dataLayer", "display: none", "Advertisement", "subscribe()"] {
        assert!(!joined.contains(forbidden), "{forbidden}");
    }
    assert!(joined.contains("vote in our poll"));
    assert_eq!(count(&doc, "scripts"), 2);
    assert_eq!(count(&doc, "unsafe hyperlink target"), 5);
    assert_eq!(count(&doc, "images"), 1);
    assert_eq!(count(&doc, "embedded content"), 1);
    assert_eq!(count(&doc, "event attributes"), 2);
    let links: Vec<_> = paragraphs(&doc)
        .into_iter()
        .flat_map(|p| p.runs.iter())
        .filter_map(|run| run.link.as_ref().map(|link| link.target.as_str()))
        .collect();
    assert_eq!(
        links,
        [
            "https://example.com/staff/maria-okafor",
            "mailto:j.rahman@example.com"
        ]
    );
}

#[test]
fn a_documentation_page_keeps_code_tables_lists_and_definitions() {
    let doc = load("documentation-page.html");
    let paragraphs = paragraphs(&doc);
    let heading = |level| {
        paragraphs
            .iter()
            .filter(|p| p.style.heading == Some(level))
            .map(|p| text(p))
            .collect::<Vec<_>>()
    };
    assert_eq!(heading(HeadingLevel::Level1), ["Widget API"]);
    assert_eq!(
        heading(HeadingLevel::Level2),
        ["Installation", "Options", "Terms"]
    );
    let code = paragraphs
        .iter()
        .find(|p| p.runs[0].style.name.as_deref() == Some("code") && text(p).contains("fn main"))
        .expect("code block");
    assert!(text(code).starts_with("use widget::Widget;\n\nfn main() {\n    let w"));
    assert!(text(code).ends_with("}"));
    let numbered: Vec<_> = paragraphs
        .iter()
        .filter_map(|p| {
            p.list
                .as_ref()
                .map(|item| (item.level, item.marker.clone(), text(p)))
        })
        .collect();
    assert_eq!(
        numbered,
        [
            (
                0,
                "1.".to_owned(),
                "Add the crate to Cargo.toml.".to_owned()
            ),
            (0, "2.".to_owned(), "Run the build:".to_owned()),
            (1, "1.".to_owned(), "Press Ctrl+B.".to_owned()),
            (1, "2.".to_owned(), "Wait for it to finish.".to_owned()),
            (0, "3.".to_owned(), "Import it.".to_owned()),
        ]
    );
    let table = tables(&doc)[0];
    assert_eq!(table.rows.len(), 4);
    assert_eq!(text(&table.rows[0].cells[2].paragraphs[0]), "Default");
    assert_eq!(
        text(&table.rows[3].cells[0].paragraphs[0]),
        "All other options"
    );
    assert_eq!(text(&table.rows[3].cells[1].paragraphs[0]), "");
    assert_eq!(text(&table.rows[3].cells[2].paragraphs[0]), "see below1");
    assert_eq!(texts(&doc)[10], "Constructor options");
    let terms: Vec<_> = paragraphs
        .iter()
        .filter(|p| p.runs.iter().all(|run| run.style.bold) && !p.runs.is_empty())
        .map(|p| text(p))
        .collect();
    assert!(terms.contains(&"Widget".to_owned()) && terms.contains(&"Size".to_owned()));
    assert!(diagnostic(&doc, "definition list").is_some());
    assert!(diagnostic(&doc, "text formatting").is_some());
    assert!(diagnostic(&doc, "horizontal rule").is_some());
}

#[test]
fn an_email_page_flattens_layout_tables_and_drops_tracking_images() {
    let doc = load("email-generated.html");
    assert_eq!(
        doc.metadata.title.as_deref(),
        Some("Your order has shipped")
    );
    assert!(doc.media.is_empty());
    assert!(!blocks(&doc)
        .iter()
        .any(|block| matches!(block, DocumentBlock::Image(_))));
    assert_eq!(count(&doc, "images"), 3);
    let joined = all_text(&doc);
    assert!(joined.contains("Hi Sam,\nYour order #10432 has shipped"));
    assert!(joined.contains("Track your parcel"));
    assert!(joined.contains("help@shop.example.com"));
    assert!(!joined.contains("font-family"));
    assert!(diagnostic(&doc, "nested tables").is_some());
    assert!(diagnostic(&doc, "style sheets").is_some());
}

#[test]
fn a_malformed_page_is_repaired_the_way_a_browser_would() {
    let doc = load("malformed.html");
    assert_eq!(doc.metadata.title.as_deref(), Some("Broken page"));
    let texts = texts(&doc);
    assert!(texts.contains(&"First paragraph with bold both italic and a stray end tag".to_owned()));
    assert!(texts
        .iter()
        .any(|t| t.starts_with("Second paragraph\nafter a break & an &unknown; entity AB ©")));
    assert!(texts.contains(&"duplicate attribute".to_owned()));
    assert!(
        texts.iter().any(|t| t.starts_with("text after underline"))
            || texts.iter().any(|t| t.starts_with("text after"))
    );
    let items: Vec<_> = paragraphs(&doc)
        .into_iter()
        .filter(|p| p.list.is_some())
        .map(|p| (p.list.as_ref().unwrap().level, text(p)))
        .collect();
    assert_eq!(
        items,
        [
            (0, "one".to_owned()),
            (0, "two".to_owned()),
            (1, "nested".to_owned())
        ]
    );
    assert_eq!(tables(&doc)[0].rows.len(), 2);
    assert!(!texts.join("\n").contains("injected"));
    assert_eq!(count(&doc, "scripts"), 1);
}

#[test]
fn an_arabic_page_keeps_right_to_left_direction_and_mixed_scripts() {
    let doc = load("arabic-rtl.html");
    assert_eq!(doc.metadata.title.as_deref(), Some("تقرير المبيعات الشهري"));
    assert_eq!(doc.metadata.language.as_deref(), Some("ar"));
    let paragraphs = paragraphs(&doc);
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert!(paragraphs
        .iter()
        .filter(|p| !text(p).starts_with("Revenue"))
        .all(|p| p.style.direction == TextDirection::RightToLeft));
    let english = paragraphs
        .iter()
        .find(|p| text(p).starts_with("Revenue"))
        .expect("ltr paragraph");
    assert_eq!(english.style.direction, TextDirection::LeftToRight);
    let table = tables(&doc)[0];
    assert_eq!(text(&table.rows[1].cells[0].paragraphs[0]), "الرياض");
    assert_eq!(text(&table.rows[1].cells[1].paragraphs[0]), "٤٥٠٠٠");
    assert!(paragraphs.iter().any(|p| text(p).contains("שלום עולם")));
}

#[test]
fn windows_1256_and_windows_1255_fixtures_decode() {
    let arabic = load("arabic-windows-1256.html");
    assert_eq!(arabic.metadata.title.as_deref(), Some("أخبار اليوم"));
    assert!(texts(&arabic).contains(&"مرحبا بكم في موقعنا، نتمنى لكم قراءة ممتعة.".to_owned()));
    let hebrew = load("hebrew-windows-1255.html");
    assert_eq!(hebrew.metadata.title.as_deref(), Some("חדשות"));
    assert!(texts(&hebrew).contains(&"שלום וברוכים הבאים לאתר שלנו.".to_owned()));
}
