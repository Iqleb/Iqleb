use super::*;

fn number(value: usize) -> Vec<u8> {
    let mut out = vec![0xff];
    out.extend_from_slice(&(value as u64).to_le_bytes());
    out
}

fn main_streams(folders: usize, sections: &[u8]) -> Vec<u8> {
    let mut out = vec![0x04, 0x06, 0x00];
    out.extend(number(folders));
    out.push(0x09);
    out.extend(vec![1; folders]);
    out.extend([0x00, 0x07, 0x0b]);
    out.extend(number(folders));
    out.push(0x00);
    out.extend([1, 1, 0].repeat(folders));
    out.push(0x0c);
    out.extend(vec![1; folders]);
    out.extend([0x0a, 0x01]);
    out.extend(vec![0; 4 * folders]);
    out.push(0x00);
    out.extend(sections);
    out.push(0x00);
    out
}

fn files(count: usize, sections: &[u8]) -> Vec<u8> {
    let mut out = vec![0x05];
    out.extend(number(count));
    out.extend(sections);
    out.push(0x00);
    out
}

fn parse(body: &[u8]) -> (Result<Parsed, ReadError>, usize) {
    VISITS.with(|visits| visits.set(0));
    let mut header = body.to_vec();
    header.push(0x00);
    let parsed = read_header(&mut Bytes::new(&header), 0, u64::MAX);
    (parsed, VISITS.with(std::cell::Cell::get))
}

fn check_repeats(build: impl Fn(usize, usize) -> Vec<u8>, what: &str) {
    let visits = [100, 800].map(|n| {
        let (parsed, visits) = parse(&build(n, n));
        let error = parsed.err().unwrap_or_else(|| panic!("{what}: accepted"));
        assert!(error.to_string().contains("appears twice"), "{what}");
        visits
    });
    assert!(visits[1] <= 8 * visits[0], "{what}: {visits:?}");
}

#[test]
fn work_on_repeated_sections_grows_with_the_header() {
    for (section, what) in [
        (&[0x08, 0x00][..], "substreams"),
        (&[0x08, 0x0a, 0x01, 0x00][..], "substreams with digests"),
    ] {
        check_repeats(|n, times| main_streams(n, &section.repeat(times)), what);
    }
    check_repeats(
        |n, times| {
            let mut sections = vec![0x08];
            sections.extend([0x0a, 0x01].repeat(times));
            sections.push(0x00);
            main_streams(n, &sections)
        },
        "digests",
    );
    for kind in [0x0f, 0x10] {
        check_repeats(
            |n, times| files(n, &[kind, 0x00].repeat(times)),
            "file flags",
        );
    }
}

#[test]
fn whole_file_and_stream_lists_do_not_repeat() {
    check_repeats(|n, times| files(n, &[]).repeat(times), "files");
    check_repeats(
        |n, times| main_streams(n, &[]).repeat(times),
        "main streams",
    );
}

#[test]
fn sections_that_appear_once_are_read() {
    let mut names = vec![0x11, 13, 0x00];
    names.extend([b'a', 0, 0, 0].repeat(3));
    let mut header = main_streams(3, &[0x08, 0x0a, 0x01, 0x00]);
    header.extend(files(3, &names));
    let (parsed, visits) = parse(&header);
    let parsed = parsed.unwrap();
    assert_eq!(parsed.folders.len(), 3);
    assert_eq!(parsed.files.len(), 3);
    assert_eq!(visits, 12);
}

#[test]
fn padding_and_unknown_file_properties_may_repeat() {
    let mut sections = [0x19, 0x02, 0x00, 0x00].repeat(3);
    sections.extend([0x40, 0x00].repeat(3));
    sections.extend([0x0e, 0x01, 0xc0]);
    sections.extend([0x11, 0x09, 0x00, b'a', 0, 0, 0, b'b', 0, 0, 0]);
    let (parsed, _) = parse(&files(2, &sections));
    assert_eq!(parsed.unwrap().files[1].name, b"b");
}
