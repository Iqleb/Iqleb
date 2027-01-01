use super::support::*;

fn stream_section(data: &mut Vec<u8>, objects: &[(u32, String)], dictionary: &str) -> usize {
    write_objects(data, objects);
    let xref = data.len();
    data.extend_from_slice(
        format!(
            "99 0 obj\n<< /Type /XRef /Size 200 /W [1 4 1] {dictionary} /Length 6 >>\nstream\n000000\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    xref
}

#[test]
fn the_newest_trailer_root_selects_the_catalog() {
    let (mut data, xref) = first_revision("Original");
    classic_section(
        &mut data,
        &tree_objects(20, "New root"),
        &format!("/Root 20 0 R /Prev {xref}"),
    );
    assert_text(&data, "New root", "Original");
}

#[test]
fn a_trailer_without_root_defers_to_the_previous_trailer() {
    let (mut data, xref) = first_revision("Original");
    let middle = classic_section(
        &mut data,
        &tree_objects(20, "Second"),
        &format!("/Root 20 0 R /Prev {xref}"),
    );
    classic_section(
        &mut data,
        &[(23, content_body("Third"))],
        &format!("/Prev {middle}"),
    );
    assert_text(&data, "Third", "Original");
}

#[test]
fn the_root_can_return_to_an_earlier_catalog() {
    let (mut data, xref) = first_revision("Original");
    let middle = classic_section(
        &mut data,
        &tree_objects(20, "Second"),
        &format!("/Root 20 0 R /Prev {xref}"),
    );
    classic_section(
        &mut data,
        &[(4, content_body("Back"))],
        &format!("/Root 1 0 R /Prev {middle}"),
    );
    assert_text(&data, "Back", "Second");
}

#[test]
fn an_xref_stream_dictionary_supplies_the_root_across_a_prev_chain() {
    let mut data = b"%PDF-1.5\n".to_vec();
    let mut objects = tree_objects(30, "Original");
    objects.push((5, FONT_BODY.to_owned()));
    let first = stream_section(&mut data, &objects, "/Root 30 0 R");
    let second = stream_section(
        &mut data,
        &tree_objects(20, "Stream root"),
        &format!("/Root 20 0 R /Prev {first}"),
    );
    assert_text(&data, "Stream root", "Original");
    stream_section(
        &mut data,
        &[(23, content_body("Stream update"))],
        &format!("/Prev {second}"),
    );
    assert_text(&data, "Stream update", "Stream root");
}

#[test]
fn a_hybrid_trailer_with_xrefstm_still_names_the_root() {
    let (mut data, xref) = first_revision("Original");
    classic_section(
        &mut data,
        &tree_objects(20, "Hybrid"),
        &format!("/Root 20 0 R /Prev {xref} /XRefStm {xref}"),
    );
    assert_text(&data, "Hybrid", "Original");
}

#[test]
fn the_first_page_trailer_of_a_linearized_layout_leads_the_chain() {
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut main = tree_objects(1, "Original");
    main.push((5, FONT_BODY.to_owned()));
    let main_xref = classic_section(&mut data, &main, "/Size 200");
    classic_section(
        &mut data,
        &tree_objects(20, "First page trailer"),
        &format!("/Root 20 0 R /Prev {main_xref}"),
    );
    assert_text(&data, "First page trailer", "Original");
}

fn long_chain(sections: usize) -> Vec<u8> {
    let (mut data, mut previous) = first_revision("Old");
    previous = classic_section(
        &mut data,
        &tree_objects(20, "Newer"),
        &format!("/Prev {previous}"),
    );
    for number in 0..sections - 2 {
        let filler = [(100 + number as u32, "<< >>".to_owned())];
        previous = classic_section(&mut data, &filler, &format!("/Prev {previous}"));
    }
    data
}

#[test]
fn the_prev_chain_is_followed_for_at_most_sixty_four_trailers() {
    assert_text(&long_chain(64), "Old", "Newer");
    assert_text(&long_chain(65), "Newer", "Old");
}

#[test]
fn a_prev_cycle_falls_back_to_the_catalog_scan() {
    let (mut data, _) = first_revision("Original");
    classic_section(&mut data, &tree_objects(20, "Highest"), "/Prev SELF");
    assert_text(&data, "Highest", "Original");
}

#[test]
fn unusable_trailer_roots_fall_back_to_the_highest_numbered_catalog() {
    let mut objects = tree_objects(1, "Lowest");
    objects.extend(tree_objects(20, "Highest"));
    objects.push((5, FONT_BODY.to_owned()));
    for (trailer, present, absent) in [
        ("", "Highest", "Lowest"),
        ("/Root 77 0 R", "Highest", "Lowest"),
        ("/Root 2 0 R", "Highest", "Lowest"),
        ("/Prev 999999", "Highest", "Lowest"),
        ("/Root 1 0 R /Prev 999999", "Lowest", "Highest"),
    ] {
        let mut data = b"%PDF-1.4\n".to_vec();
        classic_section(&mut data, &objects, trailer);
        assert_text(&data, present, absent);
    }
}

#[test]
fn a_wrong_or_missing_startxref_falls_back_to_the_catalog_scan() {
    let (data, xref) = first_revision("Original");
    let text = String::from_utf8(data).unwrap();
    for replaced in [
        text.replace(&format!("startxref\n{xref}\n"), "startxref\n7\n"),
        text.replace(&format!("startxref\n{xref}\n"), ""),
        text.replace(&format!("startxref\n{xref}\n"), "startxref\n99999999999\n"),
    ] {
        assert_text(replaced.as_bytes(), "Original", "absent");
    }
}
