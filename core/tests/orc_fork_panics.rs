use crate::orc_hardening_support::{convert_to_text, staged};
use crate::orc_type_tree_shapes::{shapes, write_orc};
use iqleb_core::OutputFormat;
use std::cell::Cell;
use std::sync::Once;

thread_local! {
    static FORK_PANICS: Cell<usize> = const { Cell::new(0) };
}

static HOOK: Once = Once::new();

fn count_panics_inside_the_fork() {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let inside_fork = info
                .location()
                .is_some_and(|location| location.file().contains("orc-rust"));
            if inside_fork {
                FORK_PANICS.with(|count| count.set(count.get() + 1));
            } else {
                previous(info);
            }
        }));
    });
}

fn panics_while_reading(orc: &std::path::Path) -> usize {
    let before = FORK_PANICS.with(Cell::get);
    let _ = convert_to_text(orc, OutputFormat::Csv);
    let _ = iqleb_core::inspect(orc, None);
    FORK_PANICS.with(Cell::get) - before
}

#[test]
fn damaged_decimal_layouts_and_integer_widths_are_refused_without_a_panic_inside_the_fork() {
    count_panics_inside_the_fork();
    let dir = tempfile::tempdir().unwrap();
    let mut read = 0;
    for (folder, prefix) in [("decimal-layout", "decimal_layout_"), ("rle-v2", "rle_v2_")] {
        let source = crate::orc_support_files::fixture_path("orc-hardening", folder);
        for entry in std::fs::read_dir(source).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if name.starts_with(prefix) && name.ends_with(".orc") {
                let orc = staged(folder, &name, dir.path());
                assert_eq!(panics_while_reading(&orc), 0, "{name}");
                read += 1;
            }
        }
    }
    assert_eq!(read, 34 + 7);
}

#[test]
fn malformed_type_trees_are_refused_without_a_panic_inside_the_fork() {
    count_panics_inside_the_fork();
    let dir = tempfile::tempdir().unwrap();
    let all = shapes();
    let count = all.len();
    for (name, _, types) in all {
        let orc = dir.path().join("shape.orc");
        write_orc(&orc, types);
        assert_eq!(panics_while_reading(&orc), 0, "{name}");
    }
    assert_eq!(count, 31);
}
