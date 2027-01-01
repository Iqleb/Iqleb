use std::path::Path;
use std::process::{Command, Output, Stdio};

const SECTION_RVA: u32 = 0x1000;
const SECTION_RAW: u32 = 0x200;
const OPTIONAL: usize = 0x98;

struct Image {
    plus: bool,
    imports: Vec<&'static str>,
    delay: Vec<&'static str>,
}

fn put16(out: &mut [u8], at: usize, value: u16) {
    out[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

struct Shape {
    directory_count: u32,
    optional_size: u16,
    sections: u16,
}

fn shape(plus: bool) -> Shape {
    Shape {
        directory_count: 16,
        optional_size: if plus { 240 } else { 224 },
        sections: 1,
    }
}

fn build(image: &Image) -> Vec<u8> {
    build_shaped(image, &shape(image.plus))
}

fn raw_start(shape: &Shape) -> u32 {
    SECTION_RAW.max(OPTIONAL as u32 + shape.optional_size as u32 + 40 * shape.sections as u32)
}

fn build_shaped(image: &Image, shape: &Shape) -> Vec<u8> {
    let optional_size = shape.optional_size;
    let directories = if image.plus { 112 } else { 96 };
    let raw = raw_start(shape);
    let mut out = vec![0u8; raw as usize];
    out[..2].copy_from_slice(b"MZ");
    put32(&mut out, 0x3c, 0x80);
    out[0x80..0x84].copy_from_slice(b"PE\0\0");
    put16(&mut out, 0x86, shape.sections);
    put16(&mut out, 0x94, optional_size);
    let optional = OPTIONAL;
    put16(&mut out, optional, if image.plus { 0x20b } else { 0x10b });
    put32(&mut out, optional + directories - 4, shape.directory_count);
    let section = optional + optional_size as usize;
    out[section..section + 6].copy_from_slice(b".idata");
    put32(&mut out, section + 12, SECTION_RVA);

    let import_table = 0u32;
    let delay_table = 20 * (image.imports.len() as u32 + 1);
    let names = delay_table + 32 * (image.delay.len() as u32 + 1);
    let mut body = vec![0u8; names as usize];
    let mut name_at = names;
    let mut place = |body: &mut Vec<u8>, name: &str| -> u32 {
        let rva = SECTION_RVA + name_at;
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        name_at += name.len() as u32 + 1;
        rva
    };
    for (index, name) in image.imports.iter().enumerate() {
        let rva = place(&mut body, name);
        put32(&mut body, 20 * index + 12, rva);
    }
    for (index, name) in image.delay.iter().enumerate() {
        let rva = place(&mut body, name);
        let at = delay_table as usize + 32 * index;
        put32(&mut body, at, 1);
        put32(&mut body, at + 4, rva);
    }
    let directory = optional + directories;
    if !image.imports.is_empty() {
        put32(&mut out, directory + 8, SECTION_RVA + import_table);
    }
    if !image.delay.is_empty() {
        put32(&mut out, directory + 8 * 13, SECTION_RVA + delay_table);
    }
    put32(&mut out, section + 8, body.len() as u32);
    put32(&mut out, section + 16, body.len() as u32);
    put32(&mut out, section + 20, raw);
    out.extend_from_slice(&body);
    out
}

fn check(dir: &Path, bytes: &[u8], extra: &[&str]) -> Output {
    let path = dir.join("fixture.exe");
    std::fs::write(&path, bytes).unwrap();
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("check-pe-imports")
        .args(extra)
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn plain(imports: Vec<&'static str>, delay: Vec<&'static str>) -> Image {
    Image {
        plus: true,
        imports,
        delay,
    }
}

#[test]
fn an_image_without_networking_imports_passes_in_both_formats() {
    let dir = tempfile::tempdir().unwrap();
    for plus in [false, true] {
        let image = Image {
            plus,
            imports: vec!["KERNEL32.dll", "bcryptprimitives.dll"],
            delay: vec![],
        };
        let output = check(dir.path(), &build(&image), &[]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).contains("2 imported libraries (0 delay-loaded)"));
        assert!(stdout(&output).contains("import KERNEL32.dll"));
    }
}

#[test]
fn an_import_of_ws2_32_fails_in_both_formats_whatever_its_case() {
    let dir = tempfile::tempdir().unwrap();
    for plus in [false, true] {
        for name in ["ws2_32.dll", "WS2_32.DLL", "Ws2_32"] {
            let image = Image {
                plus,
                imports: vec!["kernel32.dll", name],
                delay: vec![],
            };
            let output = check(dir.path(), &build(&image), &[]);
            assert!(!output.status.success(), "{name} plus={plus}");
            assert!(stderr(&output).contains(&format!("imports {name}")));
            assert!(stdout(&output).contains("REFUSED"));
        }
    }
}

#[test]
fn a_delay_loaded_networking_library_fails() {
    let dir = tempfile::tempdir().unwrap();
    for plus in [false, true] {
        let image = Image {
            plus,
            imports: vec!["kernel32.dll"],
            delay: vec!["WINHTTP.dll"],
        };
        let output = check(dir.path(), &build(&image), &[]);
        assert!(!output.status.success());
        assert!(stdout(&output).contains("delay WINHTTP.dll REFUSED"));
        assert!(stdout(&output).contains("2 imported libraries (1 delay-loaded)"));
    }
}

#[test]
fn a_delay_loaded_library_off_the_list_passes_and_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec![], vec!["shell32.dll"]);
    let output = check(dir.path(), &build(&image), &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("delay shell32.dll"));
}

#[test]
fn every_refused_library_fails() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "ws2_32.dll",
        "wsock32.dll",
        "mswsock.dll",
        "winhttp.dll",
        "wininet.dll",
        "urlmon.dll",
        "dnsapi.dll",
        "httpapi.dll",
        "webservices.dll",
    ] {
        let image = plain(vec![name], vec![]);
        let output = check(dir.path(), &build(&image), &[]);
        assert!(!output.status.success(), "{name}");
    }
}

#[test]
fn report_prints_a_refused_import_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["ws2_32.dll"], vec![]);
    let output = check(dir.path(), &build(&image), &["--report"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("ws2_32.dll REFUSED"));
}

#[test]
fn a_truncated_file_fails_clearly_at_every_cut() {
    let dir = tempfile::tempdir().unwrap();
    let image = Image {
        plus: false,
        imports: vec!["kernel32.dll", "ws2_32.dll"],
        delay: vec!["winhttp.dll"],
    };
    let bytes = build(&image);
    for cut in [0, 1, 0x3c, 0x80, 0x90, 0x98, 0x200, bytes.len() - 5] {
        let output = check(dir.path(), &bytes[..cut], &[]);
        assert!(!output.status.success(), "cut at {cut}");
        assert!(stderr(&output).contains("fixture.exe"), "cut at {cut}");
    }
    let output = check(dir.path(), &bytes[..0x90], &[]);
    assert!(stderr(&output).contains("truncated PE file"));
}

#[test]
fn a_file_that_is_not_a_pe_image_fails_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let output = check(dir.path(), b"#!/bin/sh\necho not a pe file\n", &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("not a PE file: missing MZ header"));
    let mut no_signature = vec![0u8; 0x100];
    no_signature[..2].copy_from_slice(b"MZ");
    put32(&mut no_signature, 0x3c, 0x80);
    let output = check(dir.path(), &no_signature, &[]);
    assert!(stderr(&output).contains("missing PE signature"));
}

#[test]
fn a_name_pointing_outside_every_section_fails_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["kernel32.dll"], vec![]);
    let mut bytes = build(&image);
    put32(&mut bytes, SECTION_RAW as usize + 12, 0x9000);
    let output = check(dir.path(), &bytes, &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("inside no section"));
}

#[test]
fn missing_arguments_and_unreadable_files_fail() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("check-pe-imports")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    assert!(!run(&[]).status.success());
    assert!(!run(&["--report"]).status.success());
    let output = run(&["/nonexistent/iqleb.exe"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("reading /nonexistent/iqleb.exe"));
}

#[test]
fn a_delay_load_descriptor_that_uses_addresses_is_refused_as_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec![], vec!["ws2_32.dll"]);
    let mut bytes = build(&image);
    put32(&mut bytes, SECTION_RAW as usize + 20, 0);
    let output = check(dir.path(), &bytes, &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("delay-load descriptor uses addresses"));
}

#[test]
fn a_section_table_of_96_entries_is_read_and_97_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["kernel32.dll", "ws2_32.dll"], vec![]);
    let at_limit = Shape {
        sections: 96,
        ..shape(true)
    };
    let output = check(dir.path(), &build_shaped(&image, &at_limit), &[]);
    assert!(stdout(&output).contains("import ws2_32.dll REFUSED"));
    let past_limit = Shape {
        sections: 97,
        ..shape(true)
    };
    let output = check(dir.path(), &build_shaped(&image, &past_limit), &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("97 sections, the limit is 96"));
    assert!(!stdout(&output).contains("ws2_32"));
}

#[test]
fn an_import_table_of_1024_libraries_is_read_and_1025_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let output = check(
        dir.path(),
        &build(&plain(vec!["a.dll"; 1000], vec!["b.dll"; 24])),
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("1024 imported libraries (24 delay-loaded)"));
    for (imports, delay) in [(1025, 0), (1000, 25)] {
        let image = plain(vec!["a.dll"; imports], vec!["b.dll"; delay]);
        let output = check(dir.path(), &build(&image), &[]);
        assert!(!output.status.success(), "{imports} + {delay}");
        assert!(stderr(&output).contains("more than 1024 imported libraries"));
    }
}

#[test]
fn a_library_name_of_255_bytes_is_read_and_256_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let longest: &'static str = "n".repeat(255).leak();
    let output = check(dir.path(), &build(&plain(vec![longest], vec![])), &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains(&format!("import {longest}\n")));
    let too_long: &'static str = "n".repeat(256).leak();
    let output = check(dir.path(), &build(&plain(vec![too_long], vec![])), &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("is not terminated"));
}

#[test]
fn a_name_address_is_accepted_on_the_first_and_last_byte_of_a_section_only() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = build(&plain(vec!["kernel32.dll"], vec![]));
    let size = (bytes.len() - SECTION_RAW as usize) as u32;
    for inside in [SECTION_RVA, SECTION_RVA + size - 1] {
        let mut bytes = bytes.clone();
        put32(&mut bytes, SECTION_RAW as usize + 12, inside);
        let output = check(dir.path(), &bytes, &[]);
        assert!(output.status.success(), "{inside:#x}: {}", stderr(&output));
        assert!(stdout(&output).contains("1 imported libraries"));
    }
    for outside in [SECTION_RVA - 1, SECTION_RVA + size] {
        let mut bytes = bytes.clone();
        put32(&mut bytes, SECTION_RAW as usize + 12, outside);
        let output = check(dir.path(), &bytes, &[]);
        assert!(!output.status.success(), "{outside:#x}");
        assert!(stderr(&output).contains(&format!("RVA {outside:#x} is inside no section")));
    }
}

#[test]
fn a_name_in_the_part_of_a_section_that_the_file_does_not_hold_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = build(&plain(vec!["kernel32.dll"], vec![]));
    let size = (bytes.len() - SECTION_RAW as usize) as u32;
    let header = OPTIONAL + 240;
    put32(&mut bytes, header + 8, size + 0x1000);
    put32(&mut bytes, SECTION_RAW as usize + 12, SECTION_RVA + size);
    let output = check(dir.path(), &bytes, &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("is inside no section"));
}

#[test]
fn a_directory_past_the_declared_directory_count_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["ws2_32.dll"], vec!["winhttp.dll"]);
    let counted = |directory_count: u32| {
        let shape = Shape {
            directory_count,
            ..shape(true)
        };
        check(dir.path(), &build_shaped(&image, &shape), &[])
    };
    assert!(stdout(&counted(14)).contains("2 imported libraries (1 delay-loaded)"));
    assert!(stdout(&counted(13)).contains("1 imported libraries (0 delay-loaded)"));
    assert!(stdout(&counted(2)).contains("1 imported libraries (0 delay-loaded)"));
    let none = counted(1);
    assert!(none.status.success(), "{}", stderr(&none));
    assert!(stdout(&none).contains("0 imported libraries"));
}

#[test]
fn a_directory_that_ends_with_the_optional_header_is_read_and_one_byte_short_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["kernel32.dll"], vec!["winhttp.dll"]);
    let sized = |optional_size: u16| {
        let shape = Shape {
            optional_size,
            ..shape(true)
        };
        check(dir.path(), &build_shaped(&image, &shape), &[])
    };
    assert!(stdout(&sized(224)).contains("delay winhttp.dll REFUSED"));
    let short = sized(223);
    assert!(!short.status.success());
    assert!(stderr(&short).contains("data directory 13 is outside the optional header"));
    assert!(stderr(&sized(127)).contains("data directory 1 is outside the optional header"));
}

#[test]
fn an_unknown_flag_is_refused_with_the_usage() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = build(&plain(vec!["kernel32.dll"], vec![]));
    let output = check(dir.path(), &bytes, &["--reprot"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("usage: cargo xtask check-pe-imports"));
    assert!(stdout(&output).is_empty());
}

#[test]
fn an_optional_header_that_is_neither_pe32_nor_pe32_plus_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = build(&plain(vec!["kernel32.dll"], vec![]));
    put16(&mut bytes, OPTIONAL, 0x107);
    let output = check(dir.path(), &bytes, &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unsupported PE optional header magic 0x107"));
}

#[test]
fn imports_in_a_section_after_an_empty_first_one_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let image = plain(vec!["kernel32.dll", "ws2_32.dll"], vec!["winhttp.dll"]);
    let two = Shape {
        sections: 2,
        ..shape(true)
    };
    let mut bytes = build_shaped(&image, &two);
    let first = OPTIONAL + two.optional_size as usize;
    let (empty, real) = (vec![0u8; 40], bytes[first..first + 40].to_vec());
    bytes[first..first + 40].copy_from_slice(&empty);
    bytes[first + 40..first + 80].copy_from_slice(&real);
    let output = check(dir.path(), &bytes, &[]);
    assert!(!output.status.success());
    assert!(stdout(&output).contains("3 imported libraries (1 delay-loaded)"));
    assert!(stdout(&output).contains("import ws2_32.dll REFUSED"));
    assert!(stdout(&output).contains("delay winhttp.dll REFUSED"));
}
