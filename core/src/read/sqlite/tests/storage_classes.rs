use super::*;

fn kinds_of(mask: i64) -> ColKind {
    ClassMask(mask).kind()
}

#[test]
fn storage_classes_collapse_through_the_promotion_rules() {
    assert_eq!(kinds_of(0), ColKind::Unknown, "only NULLs");
    assert_eq!(kinds_of(ClassMask::INTEGER), ColKind::Integer);
    assert_eq!(kinds_of(ClassMask::REAL), ColKind::Float);
    assert_eq!(kinds_of(ClassMask::TEXT), ColKind::Str);
    assert_eq!(kinds_of(ClassMask::BLOB), ColKind::Binary);
    assert_eq!(
        kinds_of(ClassMask::INTEGER | ClassMask::REAL),
        ColKind::Float
    );
    assert_eq!(kinds_of(ClassMask::INTEGER | ClassMask::TEXT), ColKind::Str);
    assert_eq!(kinds_of(ClassMask::REAL | ClassMask::BLOB), ColKind::Str);
    assert_eq!(
        kinds_of(ClassMask::INTEGER | ClassMask::REAL | ClassMask::TEXT | ClassMask::BLOB),
        ColKind::Str
    );
    assert_eq!(ColKind::Unknown.to_ui(), UiType::String);
}

#[test]
fn builders_carry_every_storage_class_or_refuse_it() {
    let mut text = ColumnBuilder::new(ClassMask(
        ClassMask::INTEGER | ClassMask::REAL | ClassMask::TEXT | ClassMask::BLOB,
    ));
    text.append(ValueRef::Integer(42), "c").unwrap();
    text.append(ValueRef::Real(1.5), "c").unwrap();
    text.append(ValueRef::Text(b"hi"), "c").unwrap();
    text.append(ValueRef::Blob(&[0xff, b'a']), "c").unwrap();
    text.append(ValueRef::Text(b"base64:/2E="), "c").unwrap();
    text.append(ValueRef::Null, "c").unwrap();
    let array = text.finish();
    let strings = array
        .as_any()
        .downcast_ref::<arrow::array::StringArray>()
        .unwrap();
    assert_eq!(strings.value(0), "42");
    assert_eq!(strings.value(1), "1.5");
    assert_eq!(strings.value(2), "hi");
    assert_eq!(strings.value(3), "base64:/2E=");
    assert_eq!(strings.value(4), "text:base64:/2E=");
    assert!(strings.is_null(5));

    let mut binary = ColumnBuilder::new(ClassMask(ClassMask::BLOB));
    binary
        .append(ValueRef::Blob(&[0x00, 0xff]), "payload")
        .unwrap();
    binary.append(ValueRef::Blob(&[]), "payload").unwrap();
    binary.append(ValueRef::Null, "payload").unwrap();
    let array = binary.finish();
    let values = array
        .as_any()
        .downcast_ref::<arrow::array::BinaryArray>()
        .unwrap();
    assert_eq!(values.value(0), &[0x00, 0xff]);
    assert!(values.value(1).is_empty());
    assert!(values.is_null(2));

    let mut invalid_text = ColumnBuilder::new(ClassMask(ClassMask::TEXT));
    assert_eq!(
        invalid_text
            .append(ValueRef::Text(&[0xff]), "label")
            .unwrap_err()
            .kind(),
        "value-out-of-range"
    );

    let mut float = ColumnBuilder::new(ClassMask(ClassMask::INTEGER | ClassMask::REAL));
    float.append(ValueRef::Integer(7), "c").unwrap();
    float.append(ValueRef::Real(0.25), "c").unwrap();
    float.append(ValueRef::Null, "c").unwrap();
    assert_eq!(
        float
            .append(ValueRef::Text(b"nope"), "amount")
            .unwrap_err()
            .kind(),
        "value-out-of-range"
    );

    let mut int = ColumnBuilder::new(ClassMask(ClassMask::INTEGER));
    int.append(ValueRef::Integer(-3), "c").unwrap();
    int.append(ValueRef::Null, "c").unwrap();
    let err = int.append(ValueRef::Real(1.5), "id").unwrap_err();
    assert_eq!(err.kind(), "value-out-of-range");
    assert!(err.to_string().contains("'id'"), "{err}");
}
