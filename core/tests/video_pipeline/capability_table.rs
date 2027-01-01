use std::path::PathBuf;

use iqleb_core::video::{Container, Refusal};

use super::support::KNOWN_CODECS;

fn document() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/reference/formats/video.md");
    std::fs::read_to_string(path).unwrap()
}

fn word(cell: &str) -> String {
    cell.split_whitespace().next().unwrap().to_lowercase()
}

fn rows(heading: &str) -> Vec<Vec<String>> {
    let text = document();
    let section = text.split(&format!("## {heading}")).nth(1).unwrap();
    section
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_string())
                .collect()
        })
        .collect()
}

#[test]
fn the_document_table_matches_the_container_registry_cell_by_cell() {
    let table = rows("Capability table");
    assert_eq!(table.len(), Container::ALL.len());
    for row in table {
        let container = Container::parse(&row[0]).unwrap_or_else(|| panic!("{}", row[0]));
        let tier = match container.tier() {
            Some(tier) => tier.token().to_string(),
            None => "unsupported".to_string(),
        };
        assert_eq!(word(&row[1]), tier, "{}", row[0]);
        for (column, codec) in KNOWN_CODECS.iter().enumerate() {
            let expected = match (container.tier(), container.carries(codec)) {
                (None, _) => "unsupported",
                (Some(_), true) => "remux",
                (Some(_), false) => "none",
            };
            assert_eq!(word(&row[2 + column]), expected, "{} {:?}", row[0], codec);
        }
        assert_eq!(
            word(&row[2 + KNOWN_CODECS.len()]),
            "unsupported",
            "{}",
            row[0]
        );
    }
}

#[test]
fn the_document_refusal_wording_matches_the_engine() {
    let table = rows("Unsupported containers");
    let unsupported: Vec<_> = Container::ALL
        .into_iter()
        .filter(|c| c.tier().is_none())
        .collect();
    assert_eq!(table.len(), unsupported.len());
    for (row, container) in table.iter().zip(unsupported) {
        let read = Refusal::ContainerUnsupported {
            path: "IN".to_string(),
            container,
            writing: false,
        };
        let write = Refusal::ContainerUnsupported {
            path: "OUT".to_string(),
            container,
            writing: true,
        };
        assert_eq!(row[0], container.label());
        assert_eq!(row[1], format!("`{read}`"));
        assert_eq!(row[2], format!("`{write}`"));
    }
}

#[test]
fn the_document_quotes_the_codec_not_carried_wording() {
    let refusal = Refusal::CodecNotCarried {
        output: "OUT".to_string(),
        container: "WebM".to_string(),
        codec: "H.264".to_string(),
    };

    assert!(document().contains(&refusal.to_string()));
}
