use super::support::{run, stage};
use iqleb_core::rich_content::read_docx;
use iqleb_core::OutputFormat;
use std::io::Read;

fn package_text(path: &std::path::Path) -> String {
    let file = std::fs::File::open(path).expect("docx");
    let mut archive = zip::ZipArchive::new(file).expect("zip");
    let mut text = String::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("entry");
        let mut part = String::new();
        if entry.read_to_string(&mut part).is_ok() {
            text.push_str(&part);
        }
    }
    text
}

#[test]
fn a_hostile_page_produces_no_active_content_in_the_docx() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "hostile.html",
        "<html onload=evil()><head><script src=http://evil.example/x.js></script>\
         <link rel=stylesheet href=http://evil.example/x.css><meta http-equiv=refresh content='0;url=http://evil.example'></head>\
         <body><p onclick=evil()>visible</p><a href='javascript:evil()'>js</a>\
         <img src='http://evil.example/pixel.gif' alt='remote'><iframe src='http://evil.example'></iframe>\
         <object data='http://evil.example/x.swf'></object><form action='http://evil.example'><input name=x></form>\
         <a href='file:///etc/passwd'>local</a><a href='//evil.example/x'>proto</a></body></html>",
    );
    let output = directory.path().join("hostile.docx");
    run(&input, &output, OutputFormat::Docx).expect("conversion");
    let package = package_text(&output);
    for forbidden in [
        "javascript",
        "evil.example",
        "file:///",
        "onclick",
        "<script",
        "iframe",
    ] {
        assert!(!package.contains(forbidden), "{forbidden}");
    }
    let reopened = read_docx(&output).expect("reopens").document;
    let text: String = reopened.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            iqleb_core::rich_content::DocumentBlock::Paragraph(p) => {
                Some(p.runs.iter().map(|r| r.text.as_str()).collect::<String>())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("|");
    assert_eq!(text, "visible|jsremotelocalproto");
}

#[test]
fn conversion_never_opens_a_socket() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    listener.set_nonblocking(true).expect("nonblocking");
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "local.html",
        format!(
            "<img src='http://127.0.0.1:{port}/a.png'><a href='http://127.0.0.1:{port}/'>x</a>\
             <iframe src='http://127.0.0.1:{port}/f'></iframe><link href='http://127.0.0.1:{port}/c.css' rel=stylesheet>"
        ),
    );
    let output = directory.path().join("local.docx");
    run(&input, &output, OutputFormat::Docx).expect("conversion");
    assert!(
        listener.accept().is_err(),
        "the converter connected to a local server"
    );
}
