use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const CONTAINER: &str = "META-INF/container.xml";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x00IEND\xaeB`\x82";
const WORDS: [&str; 6] = ["lorem ", "ipsum ", "dolor ", "tempo ", "magna ", "vitae "];

pub(super) const SHAPES: usize = 9;

pub(super) struct SeededBook {
    pub(super) package: String,
    pub(super) package_document: String,
    entries: Vec<(String, Vec<u8>)>,
}

impl SeededBook {
    pub(super) fn write(&self, path: &Path) {
        let mut writer = ZipWriter::new(std::fs::File::create(path).expect("create epub"));
        for (name, content) in &self.entries {
            writer
                .start_file(name.as_str(), SimpleFileOptions::default())
                .expect("start entry");
            writer.write_all(content).expect("write entry");
        }
        writer.finish().expect("finish epub");
    }
}

struct EpubSeed(u32);

impl EpubSeed {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn text(&mut self, bytes: usize) -> String {
        let mut text = String::new();
        while text.len() < bytes {
            text.push_str(WORDS[self.next() as usize % WORDS.len()]);
        }
        text
    }

    fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next().to_le_bytes()[0]).collect()
    }

    fn address(&mut self, bytes: usize) -> String {
        format!(
            "http://example.invalid/{}",
            self.text(bytes).replace(' ', "-")
        )
    }
}

struct Plan {
    directory: String,
    manifest: String,
    spine: String,
    body: String,
    extra: Vec<(String, Vec<u8>)>,
}

pub(super) fn base(shape: usize) -> usize {
    [100, 100, 500, 100, 1_000, 10, 10, 100, 10_000][shape]
}

pub(super) fn book(seed: u32, shape: usize, size: usize) -> SeededBook {
    let mut seed = EpubSeed(seed.wrapping_mul(0x9e37_79b9) | 1);
    let mut plan = Plan {
        directory: "OEBPS".to_owned(),
        manifest: String::new(),
        spine: r#"<itemref idref="c"/>"#.to_owned(),
        body: format!("<p>{}</p>", seed.text(32)),
        extra: Vec::new(),
    };
    match shape {
        0 => {
            plan.directory = vec!["d".repeat(size / 8); 8].join("/");
            plan.manifest = (0..size)
                .map(|n| format!(r#"<item id="i{n}" href="{n}"/>"#))
                .collect();
        }
        1 => {
            plan.manifest = format!(
                r#"<item id="s" href="{}s.bin" media-type="application/octet-stream"/>"#,
                "./".repeat(size)
            );
            plan.spine.push_str(&r#"<itemref idref="s"/>"#.repeat(size));
            plan.extra.push(("OEBPS/s.bin".to_owned(), seed.bytes(8)));
        }
        2 => {
            plan.body = format!(
                r#"<p><a href="{}">{}</a></p>"#,
                seed.address(size),
                "&amp;".repeat(size)
            );
        }
        3 => {
            plan.body = format!(
                "<table><tr>{}</tr>{}</table>",
                "<td/>".repeat(size),
                "<tr><td/></tr>".repeat(size)
            );
        }
        4 => {
            plan.body = format!(
                "<table><tr>{}</tr></table>",
                r#"<td colspan="64"/>"#.repeat(size)
            );
        }
        5 => {
            plan.body = format!("<p>{}</p>", seed.text(1 << 20));
            plan.spine = plan.spine.repeat(size);
        }
        6 => {
            plan.body = format!(r#"<img src="p.png" alt="{}"/>"#, seed.text(1 << 20));
            plan.spine = plan.spine.repeat(size);
        }
        7 => {
            plan.body = format!(
                r#"<p><a href="{}">{}</a></p>"#,
                seed.address(1 << 16),
                "<b>x</b>y".repeat(size)
            );
        }
        _ => {
            plan.directory = format!("OEBPS{}", format!("/{}", "d".repeat(225)).repeat(4));
            let images: String = (0..size)
                .map(|n| format!(r#"<img src="{n}.svg"/>"#))
                .collect();
            plan.body.push_str(&images);
        }
    }
    assemble(seed, plan)
}

fn assemble(mut seed: EpubSeed, plan: Plan) -> SeededBook {
    let Plan {
        directory,
        manifest,
        spine,
        body,
        extra,
    } = plan;
    let package = format!("{directory}/content.opf");
    let package_document = format!(
        r#"<package version="3.0"><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    let mut entries = vec![
        (
            CONTAINER.to_owned(),
            format!(
                r#"<container><rootfiles><rootfile full-path="{package}"/></rootfiles></container>"#
            )
            .into_bytes(),
        ),
        (package.clone(), package_document.clone().into_bytes()),
        (
            format!("{directory}/c.xhtml"),
            format!("<html><body>{body}</body></html>").into_bytes(),
        ),
        (format!("{directory}/p.png"), PNG.to_vec()),
        ("filler.bin".to_owned(), seed.bytes(1 << 19)),
    ];
    entries.extend(extra);
    SeededBook {
        package,
        package_document,
        entries,
    }
}
