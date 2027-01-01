use super::archives::zlib_zeros;

struct Pdf {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Pdf {
    fn new() -> Pdf {
        Pdf {
            bytes: b"%PDF-1.7\n".to_vec(),
            offsets: Vec::new(),
        }
    }

    fn object(&mut self, body: &[u8]) {
        self.offsets.push(self.bytes.len());
        let number = self.offsets.len();
        self.bytes
            .extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        self.bytes.extend_from_slice(body);
        self.bytes.extend_from_slice(b"\nendobj\n");
    }

    fn stream(&mut self, dictionary: &str, data: &[u8]) {
        let mut body = format!("<< {dictionary} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.object(&body);
    }

    fn finish(mut self) -> Vec<u8> {
        let table = self.bytes.len();
        self.bytes.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1).as_bytes(),
        );
        for offset in &self.offsets {
            self.bytes
                .extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        self.bytes.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
                self.offsets.len() + 1
            )
            .as_bytes(),
        );
        self.bytes
    }
}

fn pdf_with_pages(pages: usize, content: impl Fn(usize) -> (String, Vec<u8>)) -> Vec<u8> {
    let mut pdf = Pdf::new();
    pdf.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..pages).map(|n| format!("{} 0 R", 4 + 2 * n)).collect();
    pdf.object(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.join(" ")
        )
        .as_bytes(),
    );
    pdf.object(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    for n in 0..pages {
        pdf.object(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * n
            )
            .as_bytes(),
        );
        let (dictionary, data) = content(n);
        pdf.stream(&dictionary, &data);
    }
    pdf.finish()
}

pub(super) fn pdf_text_pages(pages: usize) -> Vec<u8> {
    pdf_with_pages(pages, |n| {
        (
            String::new(),
            format!("BT /F1 12 Tf 72 720 Td (page {n}) Tj ET").into_bytes(),
        )
    })
}

pub(super) fn pdf_inflating_stream(inflated: usize) -> Vec<u8> {
    pdf_with_pages(1, |_| ("/Filter /FlateDecode".into(), zlib_zeros(inflated)))
}

pub(super) fn pdf_content_operators(count: usize) -> Vec<u8> {
    pdf_with_pages(1, |_| (String::new(), b"n ".repeat(count)))
}

fn pdf_with_object_stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut pdf = Pdf::new();
    pdf.object(b"<< /Type /Catalog /Pages 2 0 R >>");
    pdf.object(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    pdf.object(
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Contents 4 0 R >>",
    );
    pdf.stream("", b"BT /F1 12 Tf 72 720 Td (page) Tj ET");
    pdf.stream(&format!("/Type /ObjStm {dictionary}"), data);
    pdf.finish()
}

pub(super) fn pdf_inflating_object_stream(inflated: usize) -> Vec<u8> {
    pdf_with_object_stream("/N 0 /First 0 /Filter /FlateDecode", &zlib_zeros(inflated))
}

pub(super) fn pdf_object_stream_member(bytes: usize) -> Vec<u8> {
    pdf_with_object_stream(
        "/N 1 /First 4",
        format!("9 0 ({})", "a".repeat(bytes)).as_bytes(),
    )
}
