#[derive(Debug, Clone, Copy)]
pub(crate) struct TiffPage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) dpi: Option<(u32, u32)>,
    pub(crate) orientation: Option<u16>,
}

pub(crate) fn page(width: u32, height: u32) -> TiffPage {
    TiffPage {
        width,
        height,
        dpi: None,
        orientation: None,
    }
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;

fn entries(page: &TiffPage) -> usize {
    9 + usize::from(page.orientation.is_some()) + if page.dpi.is_some() { 3 } else { 0 }
}

pub(crate) fn paged_tiff(pages: &[TiffPage]) -> (Vec<u8>, usize) {
    let directory = |page: &TiffPage| 2 + 12 * entries(page) + 4;
    let directories: usize = pages.iter().map(directory).sum();
    let rationals = 8 + directories;
    let pixels = rationals + 16 * pages.iter().filter(|page| page.dpi.is_some()).count();
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    let mut tail = Vec::new();
    let mut strip = pixels;
    for (index, page) in pages.iter().enumerate() {
        let bytes = (page.width * page.height) as usize;
        let mut fields = vec![
            (256, LONG, page.width),
            (257, LONG, page.height),
            (258, SHORT, 8),
            (259, SHORT, 1),
            (262, SHORT, 1),
            (273, LONG, strip as u32),
        ];
        fields.extend(page.orientation.map(|value| (274, SHORT, u32::from(value))));
        fields.extend([
            (277, SHORT, 1),
            (278, LONG, page.height),
            (279, LONG, bytes as u32),
        ]);
        if let Some((x, y)) = page.dpi {
            let at = (rationals + tail.len()) as u32;
            for value in [x, 1, y, 1] {
                tail.extend(value.to_le_bytes());
            }
            fields.extend([
                (282, RATIONAL, at),
                (283, RATIONAL, at + 8),
                (296, SHORT, 2),
            ]);
        }
        out.extend((fields.len() as u16).to_le_bytes());
        for (tag, kind, value) in fields {
            out.extend((tag as u16).to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        let next = if index + 1 == pages.len() {
            0
        } else {
            out.len() + 4
        };
        out.extend((next as u32).to_le_bytes());
        strip += bytes;
    }
    out.extend(tail);
    assert_eq!(out.len(), pixels);
    for page in pages {
        out.extend((0..page.width * page.height).map(|at| (at % 251) as u8));
    }
    (out, pixels)
}
