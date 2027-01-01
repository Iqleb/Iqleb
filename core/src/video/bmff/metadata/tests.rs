use super::super::super::limits::VideoLimits;
use super::*;

fn item(kind: &FourCc, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, kind, |out| data_box(out, value));
    out
}

fn meta(key: &str, items: usize) -> Vec<u8> {
    let mut out = vec![0; 4];
    put_full(&mut out, b"keys", 0, 0, |out| {
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&(key.len() as u32 + 8).to_be_bytes());
        out.extend_from_slice(b"mdta");
        out.extend_from_slice(key.as_bytes());
    });
    put(&mut out, b"ilst", |out| {
        for _ in 0..items {
            out.extend(item(&1_u32.to_be_bytes(), "v"));
        }
    });
    out
}

fn budget(limit: usize) -> FieldBudget {
    FieldBudget { held: 0, limit }
}

fn read(body: &[u8], budget: &mut FieldBudget) -> Result<Vec<Field>, CodecError> {
    read_meta(
        body,
        &mut StructureGuard::new(&VideoLimits::default()),
        budget,
    )
}

#[test]
fn every_copy_of_a_name_and_a_value_is_charged() {
    let key = "k".repeat(1000);
    let field = FIELD_COPIES * (std::mem::size_of::<Field>() + 1001);
    for items in [10, 80] {
        let mut held = budget(usize::MAX);
        let fields = read(&meta(&key, items), &mut held).unwrap();
        assert_eq!(fields, vec![(key.clone(), "v".to_string()); items]);
        assert_eq!(held.held, items * field);
    }
}

#[test]
fn fields_that_fill_the_budget_are_read_and_one_more_is_refused() {
    let field = FIELD_COPIES * (std::mem::size_of::<Field>() + 1001);
    let key = "k".repeat(1000);
    assert_eq!(
        read(&meta(&key, 20), &mut budget(20 * field))
            .unwrap()
            .len(),
        20
    );
    let error = read(&meta(&key, 21), &mut budget(20 * field)).unwrap_err();
    assert!(matches!(
        error,
        CodecError::Limit(StructureLimit::Memory { bytes, budget })
            if bytes == 21 * field && budget == 20 * field
    ));
}

#[test]
fn text_atoms_and_items_share_the_budget() {
    let mut body = Vec::new();
    put(&mut body, b"\xA9nam", |out| {
        out.extend_from_slice(&5_u16.to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(b"first");
    });
    put(&mut body, b"meta", |out| {
        out.extend_from_slice(&[0; 4]);
        put(out, b"ilst", |out| {
            out.extend(item(b"\xA9nam", "again"));
            out.extend(item(b"\xA9ART", "someone"));
        });
    });
    let mut held = budget(usize::MAX);
    let mut guard = StructureGuard::new(&VideoLimits::default());
    let (fields, _) = read_udta(&body, &mut guard, &mut held).unwrap();
    let expected = [("title", "first"), ("artist", "someone")];
    assert_eq!(
        fields,
        expected.map(|(name, value)| (name.to_string(), value.to_string()))
    );
    let text = "titlefirst".len() + "titleagain".len() + "artistsomeone".len();
    assert_eq!(
        held.held,
        FIELD_COPIES * (3 * std::mem::size_of::<Field>() + text)
    );
    assert!(read_udta(&body, &mut guard, &mut budget(held.held - 1)).is_err());
}

#[test]
fn an_item_without_a_text_value_is_left_out() {
    let mut body = vec![0; 4];
    put(&mut body, b"ilst", |out| {
        put(out, b"\xA9nam", |_| {});
        put(out, b"\xA9ART", |out| {
            put(out, b"data", |out| out.extend_from_slice(&[0; 8]))
        });
        out.extend(item(b"\xA9alb", "kept"));
    });
    let mut held = budget(usize::MAX);
    assert_eq!(
        read(&body, &mut held).unwrap(),
        [("album".to_string(), "kept".to_string())]
    );
}
