#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use iqleb_core::rich_content::read_pdf;
use peak_alloc::{peak_of, ReallocTrackingAllocator};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

const CHARGED_BYTES: usize = 32_768 * 48;
const ROWS: usize = 254;
const PIECES_PER_ROW: usize = 129;

fn page(content: &str) -> Vec<u8> {
    format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 3000] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>\nendobj\ntrailer\n<< /Size 6 /Root 1 0 R >>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}

fn rows(piecewise: bool) -> String {
    let mut content = String::from("BT /F1 4 Tf\n");
    for row in 0..ROWS {
        let y = 2900 - 10 * row;
        content += &format!("1 0 0 1 72 {y} Tm ");
        if piecewise {
            content += &"(a) Tj 2.4 0 Td ".repeat(PIECES_PER_ROW);
        } else {
            content += &format!("({}) Tj", "a".repeat(PIECES_PER_ROW));
        }
        content.push('\n');
    }
    content + "ET"
}

fn read_peak(content: &str) -> usize {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("rows.pdf");
    std::fs::write(&path, page(content)).unwrap();
    peak_of(|| read_pdf(&path).expect("page converts")).1
}

#[test]
fn kept_extents_stay_within_the_figure_reserved_for_them() {
    let piecewise = rows(true);
    let joined = rows(false);
    let padded = format!("{joined}{}", " ".repeat(piecewise.len() - joined.len()));
    read_peak(&piecewise);
    let with_extents = read_peak(&piecewise);
    let without = read_peak(&padded);
    let extra = with_extents.saturating_sub(without);
    assert!(extra > CHARGED_BYTES / 4, "{with_extents} {without}");
    assert!(extra <= CHARGED_BYTES, "{with_extents} {without}");
}
