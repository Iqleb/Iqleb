use std::io::Read;
use std::path::Path;

pub(crate) fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(crate) fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

pub(crate) fn token<'a>(dictionary: &'a str, key: &str) -> &'a str {
    let at = dictionary
        .find(&format!("{key} "))
        .unwrap_or_else(|| panic!("{key} missing from {dictionary}"))
        + key.len()
        + 1;
    dictionary[at..].split([' ', ']']).next().unwrap()
}

pub(crate) fn reference(dictionary: &str, key: &str) -> usize {
    token(dictionary, key).parse().unwrap()
}

pub(crate) fn numbers(text: &str) -> Vec<f64> {
    text.split([' ', '[', ']'])
        .filter_map(|word| word.parse().ok())
        .collect()
}

pub(crate) struct Parsed {
    pub(crate) bytes: Vec<u8>,
    offsets: Vec<usize>,
}

pub(crate) struct Page {
    pub(crate) media: Vec<f64>,
    pub(crate) matrix: Vec<f64>,
    pub(crate) image: usize,
}

impl Parsed {
    pub(crate) fn read(path: &Path) -> Parsed {
        let bytes = std::fs::read(path).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7\n%"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let tail = rfind(&bytes, b"startxref\n").unwrap() + 10;
        let xref: usize = std::str::from_utf8(&bytes[tail..])
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let table = std::str::from_utf8(&bytes[xref..]).unwrap();
        let mut lines = table.lines();
        assert_eq!(lines.next(), Some("xref"));
        let size: usize = lines.next().unwrap()[2..].parse().unwrap();
        assert_eq!(lines.next(), Some("0000000000 65535 f "));
        let offsets: Vec<usize> = lines
            .take(size - 1)
            .map(|line| {
                assert_eq!(line.len(), 19);
                line[..10].parse().unwrap()
            })
            .collect();
        for (index, offset) in offsets.iter().enumerate() {
            let header = format!("{} 0 obj\n", index + 1);
            assert!(bytes[*offset..].starts_with(header.as_bytes()), "{header}");
        }
        assert!(table.contains(&format!("/Size {size} ")));
        Parsed { bytes, offsets }
    }

    pub(crate) fn body(&self, id: usize) -> &[u8] {
        &self.bytes[self.offsets[id - 1]..]
    }

    pub(crate) fn dictionary(&self, id: usize) -> String {
        let body = self.body(id);
        let start = find(body, b"\n").unwrap() + 1;
        let end = [find(body, b"\nstream\n"), find(body, b"\nendobj\n")]
            .into_iter()
            .flatten()
            .min()
            .unwrap();
        String::from_utf8(body[start..end].to_vec()).unwrap()
    }

    pub(crate) fn stream(&self, id: usize) -> Vec<u8> {
        let dictionary = self.dictionary(id);
        let length: usize = self
            .dictionary(reference(&dictionary, "/Length"))
            .parse()
            .unwrap();
        let body = self.body(id);
        let start = find(body, b"\nstream\n").unwrap() + 8;
        let raw = &body[start..start + length];
        assert!(body[start + length..].starts_with(b"\nendstream\nendobj\n"));
        if dictionary.contains("/Filter /FlateDecode") {
            let mut decoded = Vec::new();
            flate2::read::ZlibDecoder::new(raw)
                .read_to_end(&mut decoded)
                .unwrap();
            decoded
        } else {
            raw.to_vec()
        }
    }

    pub(crate) fn kids(&self) -> (usize, Vec<usize>) {
        let trailer = &self.bytes[rfind(&self.bytes, b"trailer\n").unwrap()..];
        let trailer = String::from_utf8_lossy(trailer).into_owned();
        let catalog = self.dictionary(reference(&trailer, "/Root"));
        assert!(catalog.contains("/Type /Catalog"));
        let tree_id = reference(&catalog, "/Pages");
        let tree = self.dictionary(tree_id);
        let kids_at = tree.find("/Kids [").unwrap() + 7;
        let kids: Vec<usize> = tree[kids_at..tree[kids_at..].find(']').unwrap() + kids_at]
            .split(" 0 R")
            .filter_map(|id| id.trim().parse().ok())
            .collect();
        assert_eq!(reference(&tree, "/Count"), kids.len());
        (tree_id, kids)
    }

    pub(crate) fn pages(&self) -> Vec<Page> {
        let (tree_id, kids) = self.kids();
        kids.into_iter()
            .map(|kid| {
                let page = self.dictionary(kid);
                assert!(page.contains("/Type /Page "));
                assert_eq!(reference(&page, "/Parent"), tree_id);
                let media_at = page.find("/MediaBox [").unwrap() + 10;
                let media =
                    numbers(&page[media_at..page[media_at..].find(']').unwrap() + media_at]);
                let content =
                    String::from_utf8(self.stream(reference(&page, "/Contents"))).unwrap();
                assert!(content.starts_with("q ") && content.ends_with(" cm /Im0 Do Q"));
                Page {
                    media,
                    matrix: numbers(&content),
                    image: reference(&page, "/Im0"),
                }
            })
            .collect()
    }
}

pub(crate) fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 1e-3, "{actual:?} vs {expected:?}");
    }
}
