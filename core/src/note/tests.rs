use super::*;

fn note(kind: NoteKind) -> Note {
    Note::new("text", NoteDetail::new(kind))
}

fn refused(notes: &[Note]) -> String {
    match refuse_loss(notes, Path::new("out.xlsx")) {
        Err(IqlebError::FidelityLoss { output, kinds, .. }) => {
            assert_eq!(output, "out.xlsx");
            kinds
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn notes_without_loss_are_accepted() {
    let notes = [note(NoteKind::FrameChosen), note(NoteKind::TypeRecovery)];
    assert!(refuse_loss(&notes, Path::new("out.xlsx")).is_ok());
    assert!(refuse_loss(&[], Path::new("out.xlsx")).is_ok());
}

#[test]
fn a_loss_in_the_primary_detail_is_refused() {
    assert_eq!(
        refused(&[note(NoteKind::IntegerPrecision)]),
        "integerPrecision"
    );
}

#[test]
fn a_loss_only_in_the_extra_details_is_refused() {
    let mut primary = note(NoteKind::FrameChosen);
    primary.more = vec![NoteDetail::new(NoteKind::SerialDatesKept)];
    assert_eq!(refused(&[primary]), "serialDatesKept");
}

#[test]
fn a_loss_only_in_a_combined_note_is_refused() {
    let inner = Note::combine(vec![
        note(NoteKind::MultiFrame),
        note(NoteKind::DecimalPrecision),
    ]);
    let outer = Note::combine(vec![note(NoteKind::FrameChosen), inner.unwrap()]).unwrap();
    assert_eq!(refused(&[outer]), "decimalPrecision");
}

#[test]
fn kinds_are_listed_once_in_first_seen_order() {
    let notes = [
        note(NoteKind::TransparencyFlattened),
        note(NoteKind::FrameChosen),
        note(NoteKind::ColorProfileDropped),
        note(NoteKind::TransparencyFlattened),
    ];
    assert_eq!(
        refused(&notes),
        "transparencyFlattened, colorProfileDropped"
    );
}
