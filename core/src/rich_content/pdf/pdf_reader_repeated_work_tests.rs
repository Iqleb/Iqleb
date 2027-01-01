use super::annotations::MERGE_COPY_BYTES;
use super::fonts::FONT_ENTRY_PARSES;
use super::images::IMAGE_DECISIONS;
use super::structure::CATEGORY_BUILDS;
use super::test_support::*;
use crate::test_support::Lcg;

const FEW: usize = 8;
const MANY: usize = 8 * FEW;
const TABLE_NAMES: usize = 40;

fn table(rng: &mut Lcg, prefix: &str, target: u32, fixed: &str) -> String {
    let mut entries = (0..TABLE_NAMES)
        .map(|_| format!("/{} {target} 0 R", rng.name(prefix)))
        .collect::<Vec<_>>();
    entries.push(fixed.to_owned());
    entries.join(" ")
}

fn assemble(page_extra: &str, content: &str, objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut push = |number: u32, body: &[u8]| {
        data.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        data.extend_from_slice(body);
        data.extend_from_slice(b"\nendobj\n");
    };
    push(1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push(2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push(
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {page_extra} /Contents 4 0 R >>"
        )
        .as_bytes(),
    );
    push(4, stream_object(content).as_bytes());
    push(5, HELVETICA_WIN_ANSI.as_bytes());
    for (number, body) in objects {
        push(*number, body);
    }
    data.extend_from_slice(b"trailer\n<< /Size 40 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n");
    data
}

fn image_object(dict: &str) -> Vec<u8> {
    let jpeg = tiny_jpeg();
    let mut object = format!(
        "<< /Type /XObject /Subtype /Image /Width 16 /Height 16 {dict} /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    object.extend_from_slice(&jpeg);
    object.extend_from_slice(b"\nendstream");
    object
}

fn form_invocations(count: usize) -> Vec<u8> {
    let mut rng = Lcg(7);
    let fonts = table(&mut rng, "Fa", 5, "/F1 5 0 R");
    let xobjects = table(&mut rng, "Xa", 7, "/Im1 7 0 R");
    let form = form_object(
        &format!("/Resources << /Font << {fonts} >> /XObject << {xobjects} >> >>"),
        b"BT /F1 12 Tf 72 700 Td (x) Tj ET 10 0 0 10 72 600 cm /Im1 Do",
    );
    let content = format!(
        "{}BT /F1 12 Tf 72 100 Td (y) Tj ET",
        "/Fm1 Do\n".repeat(count)
    );
    assemble(
        "/Resources << /Font << /F1 5 0 R >> /XObject << /Fm1 6 0 R >> >>",
        &content,
        &[
            (6, form),
            (7, image_object("/Filter /DCTDecode /ColorSpace /DeviceRGB")),
        ],
    )
}

fn table_steps(data: &[u8]) -> usize {
    CATEGORY_BUILDS.set(0);
    FONT_ENTRY_PARSES.set(0);
    converts(data);
    CATEGORY_BUILDS.get() + FONT_ENTRY_PARSES.get()
}

fn image_uses(dict: &str, count: usize) -> Vec<u8> {
    let content = format!(
        "BT /F1 12 Tf 72 700 Td (x) Tj ET\n{}",
        "q 10 0 0 10 72 600 cm /Im1 Do Q\n".repeat(count)
    );
    assemble(
        "/Resources << /Font << /F1 5 0 R >> /XObject << /Im1 6 0 R >> >>",
        &content,
        &[(6, image_object(dict))],
    )
}

fn image_steps(dict: &str, count: usize) -> usize {
    IMAGE_DECISIONS.set(0);
    converts(&image_uses(dict, count));
    IMAGE_DECISIONS.get()
}

fn merged_annotations(count: usize) -> Vec<u8> {
    let mut rng = Lcg(11);
    let notes = (0..count)
        .map(|_| {
            format!(
                "<< /Type /Annot /Subtype /FreeText /Rect [130 710 330 730] /Contents ({}) >>",
                rng.name("w")
            )
        })
        .collect::<Vec<_>>();
    let annots = (0..count)
        .map(|index| format!("{} 0 R", index + 6))
        .collect::<Vec<_>>()
        .join(" ");
    let notes = notes.iter().map(String::as_str).collect::<Vec<_>>();
    annotated_pdf(&format!("/Annots [{annots}]"), &notes)
}

fn merge_steps(count: usize) -> usize {
    MERGE_COPY_BYTES.set(0);
    converts(&merged_annotations(count));
    MERGE_COPY_BYTES.get()
}

#[test]
fn form_invocations_reuse_the_tables_of_their_resources() {
    let few = table_steps(&form_invocations(FEW));
    let many = table_steps(&form_invocations(MANY));
    assert_eq!(few, many);
}

#[test]
fn an_image_object_is_decided_once_however_often_it_is_used() {
    for dict in [
        "/Filter /DCTDecode /ColorSpace /DeviceRGB",
        "/Filter /DCTDecode /ColorSpace /DeviceRGB /SMask 5 0 R",
        "/Filter /DCTDecode /ColorSpace /DeviceRGB /Decode [1 0 1 0 1 0]",
        "/ColorSpace /DeviceRGB",
    ] {
        assert_eq!(image_steps(dict, FEW), image_steps(dict, MANY), "{dict}");
    }
}

#[test]
fn the_annotation_merge_copies_a_number_of_bytes_linear_in_its_input() {
    let few = merge_steps(FEW);
    let many = merge_steps(MANY);
    assert!(few > 0);
    assert!(many < 9 * few, "{few} {many}");
}
