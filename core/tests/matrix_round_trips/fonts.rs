use super::support::{converted, fixture, to, write};
use iqleb_core::font::{read_collection, read_font, read_member, Font, FontLimits};
use iqleb_core::{ConvertOptions, OutputFormat, SheetSelector};

fn font_bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture(&format!("fonts/{name}"))).unwrap()
}

fn tables_of(font: &Font) -> Vec<([u8; 4], Vec<u8>)> {
    let mut tables: Vec<_> = font
        .tables
        .iter()
        .filter(|table| &table.tag != b"head")
        .map(|table| (table.tag, table.data.clone()))
        .collect();
    tables.sort();
    tables
}

fn single(bytes: &[u8]) -> Font {
    read_font(bytes, &FontLimits::default()).unwrap().1
}

fn member(bytes: &[u8], index: usize) -> Font {
    let limits = FontLimits::default();
    let collection = read_collection(bytes, &limits).unwrap();
    read_member(bytes, &collection, index, &limits).unwrap()
}

#[test]
fn every_remaining_collection_route_keeps_the_chosen_members_tables() {
    for (fixture_name, as_name, index, output) in [
        ("mixed.ttc", "set.otc", 0, OutputFormat::Ttf),
        ("cff-pair.otc", "set.otc", 1, OutputFormat::Woff),
        ("cff-pair.otc", "set.otc", 1, OutputFormat::Woff2),
        ("cjk-pair.ttc", "set.ttc", 1, OutputFormat::Woff),
        ("mixed.ttc", "set.ttc", 2, OutputFormat::Otf),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let bytes = font_bytes(fixture_name);
        let source = write(dir.path(), as_name, &bytes);
        let options = ConvertOptions {
            sheet: Some(SheetSelector::Index(index)),
            ..to(output)
        };
        let made = std::fs::read(converted(&source, &options, "made")).unwrap();
        assert_eq!(
            tables_of(&single(&made)),
            tables_of(&member(&bytes, index)),
            "{as_name} member {index} -> {output}"
        );
    }
}

fn eot_around(font: &[u8]) -> Vec<u8> {
    let template = font_bytes("latin.eot");
    let carried = u32::from_le_bytes(template[4..8].try_into().unwrap()) as usize;
    let mut eot = template[..template.len() - carried].to_vec();
    eot.extend_from_slice(font);
    let total = eot.len() as u32;
    eot[0..4].copy_from_slice(&total.to_le_bytes());
    eot[4..8].copy_from_slice(&(font.len() as u32).to_le_bytes());
    eot
}

#[test]
fn woff2_and_eot_with_cff_outlines_convert_to_otf() {
    for (name, bytes) in [
        ("cff.woff2", font_bytes("cff.fonttools.woff2")),
        ("cff.eot", eot_around(&font_bytes("cff.otf"))),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = write(dir.path(), name, &bytes);
        let made = std::fs::read(converted(&source, &to(OutputFormat::Otf), "made")).unwrap();
        assert!(made.starts_with(b"OTTO"), "{name}");
        assert_eq!(
            tables_of(&single(&made)),
            tables_of(&single(&font_bytes("cff.otf"))),
            "{name}"
        );
    }
}
