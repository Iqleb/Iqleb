use iqleb_core::video::Container;

use super::support::*;

#[test]
fn a_budget_of_one_kilobyte_refuses_every_fixture_before_writing() {
    for name in FIXTURES {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let outcome = convert_with(
            &bytes,
            extension,
            Container::Mkv,
            &limited(|l| l.memory_bytes = Some(1024)),
        );
        assert_refused_with(&outcome, "video-needs-memory", name);
        assert!(!outcome.output.exists(), "{name}");
    }
}

#[test]
fn a_budget_equal_to_the_peak_converts_and_one_byte_less_is_refused() {
    for name in FIXTURES {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let target = Container::Mkv;
        let peak = convert_bytes(&bytes, extension, target)
            .result
            .unwrap()
            .peak_memory_bytes;
        convert_with(
            &bytes,
            extension,
            target,
            &limited(|l| l.memory_bytes = Some(peak)),
        )
        .result
        .unwrap();
        let outcome = convert_with(
            &bytes,
            extension,
            target,
            &limited(|l| l.memory_bytes = Some(peak - 1)),
        );
        assert_refused_with(&outcome, "video-needs-memory", name);
    }
}
