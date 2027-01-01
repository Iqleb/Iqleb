use super::*;

#[test]
fn generated_ipc_contract_is_up_to_date() {
    let checked_in = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/ipc.generated.ts");
    check_stale(&checked_in, &render()).unwrap();
}

#[test]
fn render_lists_the_note_kinds_the_engine_calls_a_loss() {
    let rendered = render();
    let (_, list) = rendered
        .split_once("export const LOSS_NOTE_KINDS: readonly NoteKind[] = [\n")
        .expect("render() is missing LOSS_NOTE_KINDS");
    let (list, _) = list.split_once("];").unwrap();
    for loss in [
        "transparencyFlattened",
        "audioResampled",
        "integerPrecision",
    ] {
        assert!(
            list.contains(&format!("  {},\n", ts_string(loss))),
            "{loss}"
        );
    }
    for plain in ["jsonWrapper", "frameChosen", "typeRecovery"] {
        assert!(!list.contains(&ts_string(plain)), "{plain}");
    }
    let (_, kinds) = rendered.split_once("export type NoteKind = ").unwrap();
    let (kinds, _) = kinds.split_once(';').unwrap();
    for code in kinds.split(" | ") {
        let kind: NoteKind = serde_json::from_str(code).unwrap();
        assert_eq!(list.contains(code), kind.is_loss(), "{kind:?}");
    }
}
