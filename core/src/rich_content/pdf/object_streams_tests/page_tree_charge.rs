use super::*;

fn pages_pdf(kids: u32) -> Vec<u8> {
    let mut data = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec();
    let refs: Vec<String> = (0..kids)
        .map(|page| format!("{} 0 R", 100 + page))
        .collect();
    data.extend_from_slice(
        format!(
            "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {kids} >>\nendobj\n",
            refs.join(" ")
        )
        .as_bytes(),
    );
    for page in 0..kids {
        data.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R >>\nendobj\n",
                100 + page
            )
            .as_bytes(),
        );
    }
    data.extend_from_slice(b"startxref\n0\n%%EOF\n");
    data
}

#[test]
fn the_kids_list_of_a_pages_node_is_charged_to_the_retained_bytes() {
    let kids = 300u32;
    let data = pages_pdf(kids);
    let control = WorkControl::default();
    let attempt = |limit: u64, walk: bool| {
        let mut limits = ProcessingLimits::default().pdf;
        limits.max_retained_bytes = limit;
        let mut budget = PdfBudget::new(limits, &control);
        let Ok(objects) = scan_objects(&data, &mut budget, &control) else {
            return false;
        };
        if !walk {
            return true;
        }
        let catalog = find_catalog(&data, &objects, &control).expect("catalog");
        page_order_from_tree(catalog, &objects, &mut budget, &control).is_ok()
    };
    let scanned = smallest_passing(|limit| attempt(limit, false));
    let walked = smallest_passing(|limit| attempt(limit, true));
    assert_eq!(
        walked - scanned,
        u64::from(kids) * std::mem::size_of::<ObjectId>() as u64
    );
}
