use std::io::{self, Cursor};

use super::*;

struct FullAfter {
    inner: Cursor<Vec<u8>>,
    room: usize,
}

impl Write for FullAfter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.room < buf.len() {
            return Err(io::Error::from_raw_os_error(28));
        }
        self.room -= buf.len();
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for FullAfter {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}

#[test]
fn a_full_disk_mid_package_is_remembered_and_the_drop_finalize_is_silent() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::PageBreak],
            headers: HeaderFooterSet::default(),
            footers: HeaderFooterSet::default(),
        }],
        ..Document::default()
    };
    let plan = DocxWritePlan::new(&document, Page::LETTER).unwrap();
    let mut sink = FirstFailure::uncancellable(FullAfter {
        inner: Cursor::new(Vec::new()),
        room: 300,
    });
    let built = write_parts(&mut sink, &plan, &WorkControl::default());
    assert!(built.is_err());
    assert_eq!(sink.take_failure().unwrap().raw_os_error(), Some(28));
}

#[cfg(target_os = "linux")]
#[test]
fn a_package_written_to_a_full_device_reports_the_remembered_failure_alone() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::PageBreak],
            headers: HeaderFooterSet::default(),
            footers: HeaderFooterSet::default(),
        }],
        ..Document::default()
    };
    let plan = DocxWritePlan::new(&document, Page::LETTER).unwrap();
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let error = write_package(full, &plan, &WorkControl::default()).unwrap_err();
    let message = error.to_string();
    assert!(
        matches!(error, DocxWriteError::TempUnusable { .. }),
        "{message}"
    );
    assert_eq!(error.kind(), "io", "{message}");
    assert!(
        message.starts_with("Could not create the staged DOCX package"),
        "{message}"
    );
    assert!(
        message.contains(&std::io::Error::from_raw_os_error(28).to_string()),
        "{message}"
    );
    assert_eq!(message.matches("(os error").count(), 1, "{message}");
    assert!(!message.contains("i/o error"), "{message}");
    assert!(!message.contains("ZipWriter"), "{message}");
}

struct FullAfterSeeks {
    inner: Cursor<Vec<u8>>,
    seeks_left: usize,
    seeks_seen: usize,
}

impl Write for FullAfterSeeks {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.seeks_seen > self.seeks_left {
            return Err(io::Error::from_raw_os_error(28));
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for FullAfterSeeks {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.seeks_seen += 1;
        self.inner.seek(position)
    }
}

fn page_break_document() -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::PageBreak],
            headers: HeaderFooterSet::default(),
            footers: HeaderFooterSet::default(),
        }],
        ..Document::default()
    }
}

fn through<W: Write + Seek>(sink: W) -> DocxWriteError {
    let document = page_break_document();
    let plan = DocxWritePlan::new(&document, Page::LETTER).unwrap();
    write_through(
        &mut FirstFailure::uncancellable(sink),
        &plan,
        &WorkControl::default(),
    )
    .unwrap_err()
}

fn assert_remembered_failure_alone(error: &DocxWriteError) {
    let message = error.to_string();
    assert!(
        matches!(error, DocxWriteError::TempUnusable { .. }),
        "{message}"
    );
    assert_eq!(error.kind(), "io", "{message}");
    assert!(
        message.starts_with("Could not create the staged DOCX package"),
        "{message}"
    );
    assert!(
        message.contains(&std::io::Error::from_raw_os_error(28).to_string()),
        "{message}"
    );
    assert_eq!(message.matches("(os error").count(), 1, "{message}");
    assert!(!message.contains("i/o error"), "{message}");
    assert!(!message.contains("ZipWriter"), "{message}");
}

#[test]
fn a_package_that_is_full_before_the_first_byte_reports_the_remembered_failure_alone() {
    assert_remembered_failure_alone(&through(FullAfter {
        inner: Cursor::new(Vec::new()),
        room: 0,
    }));
}

#[test]
fn a_package_that_fills_in_the_final_directory_reports_the_remembered_failure_alone() {
    let document = page_break_document();
    let plan = DocxWritePlan::new(&document, Page::LETTER).unwrap();
    let mut whole = FirstFailure::uncancellable(Cursor::new(Vec::new()));
    write_through(&mut whole, &plan, &WorkControl::default()).unwrap();
    let length = whole.inner().get_ref().len();
    assert_remembered_failure_alone(&through(FullAfter {
        inner: Cursor::new(Vec::new()),
        room: length - 1,
    }));
}

#[test]
fn a_package_that_fills_at_the_first_seek_back_reports_the_remembered_failure_alone() {
    assert_remembered_failure_alone(&through(FullAfterSeeks {
        inner: Cursor::new(Vec::new()),
        seeks_left: 0,
        seeks_seen: 0,
    }));
}

#[test]
fn a_refused_link_target_names_every_kind_that_is_accepted() {
    let check = |target: &str| {
        validate::validate_link(&Link {
            target: target.to_owned(),
            title: None,
        })
    };
    for target in [
        "http://a.example",
        "https://a.example",
        "mailto:a@b.example",
        "#place",
    ] {
        check(target).unwrap();
    }
    let refusal = check("file:///etc/hosts").unwrap_err().to_string();
    for kind in ["http,", "https,", "mailto,", "#fragment"] {
        assert!(refusal.contains(kind), "{refusal}");
    }
}
