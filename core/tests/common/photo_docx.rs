use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const PHOTO_COUNT: usize = 5;
pub const PHOTO_BYTES: usize = 14 * 1024 * 1024;

const PNG_SIGNATURE: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

pub const SAMPLE_IMAGES: [(&str, &[u8]); 3] = [
    (
        "picture.png",
        &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x01],
    ),
    (
        "picture.jpg",
        &[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F'],
    ),
    ("picture.gif", b"GIF89a\x01\x00\x01\x00"),
];

pub fn write_photo_report(dir: &Path) -> PathBuf {
    let mut photo = PNG_SIGNATURE.to_vec();
    photo.resize(PHOTO_BYTES, 0);
    let names: Vec<String> = (0..PHOTO_COUNT)
        .map(|index| format!("photo{index}.png"))
        .collect();
    let images: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), photo.as_slice()))
        .collect();
    write_image_docx(&dir.join("photos.docx"), "Photo report", &images)
}

pub fn write_image_docx(path: &Path, heading: &str, images: &[(&str, &[u8])]) -> PathBuf {
    let mut zip = ZipWriter::new(File::create(path).expect("create image DOCX"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut relationships = String::new();
    let mut body = format!("<w:p><w:r><w:t>{heading}</w:t></w:r></w:p>");
    for (index, (name, _)) in images.iter().enumerate() {
        relationships.push_str(&format!(
            r#"<Relationship Id="rPhoto{index}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{name}"/>"#
        ));
        body.push_str(&format!(
            r#"<w:p><w:r><w:drawing><wp:inline><wp:docPr id="{id}" name="Picture {id}" descr="Photo {index}"/><a:graphic><a:graphicData><a:blip r:embed="rPhoto{index}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            id = index + 1
        ));
    }
    let parts = [
        (
            "[Content_Types].xml".to_owned(),
            include_str!("../fixtures/docx/content-types.xml").to_owned(),
        ),
        (
            "_rels/.rels".to_owned(),
            include_str!("../fixtures/docx/root-rels.xml").to_owned(),
        ),
        (
            "docProps/core.xml".to_owned(),
            include_str!("../fixtures/docx/core-properties.xml").to_owned(),
        ),
        (
            "word/_rels/document.xml.rels".to_owned(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relationships}</Relationships>"#
            ),
        ),
        (
            "word/document.xml".to_owned(),
            format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>{body}</w:body></w:document>"#
            ),
        ),
    ];
    for (name, content) in &parts {
        zip.start_file(name, options).expect("start part");
        zip.write_all(content.as_bytes()).expect("write part");
    }
    for (name, bytes) in images {
        zip.start_file(
            format!("word/media/{name}"),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .expect("start image");
        zip.write_all(bytes).expect("write image");
    }
    zip.finish().expect("finish image DOCX");
    path.to_path_buf()
}
