use std::process::Command;

use super::support::write;

const CHILD: &str = "IQLEB_XML_RECORDS_SHARE_CHILD";

fn records(count: usize, parts: usize) -> String {
    let mut state = 7u64;
    let mut random = |below: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % below
    };
    let mut out = String::from("<rows>");
    for _ in 0..count {
        out.push_str("<row at='1'>");
        for _ in 0..parts {
            let name = random(20);
            let text = "text ".repeat(1 + random(12) as usize);
            out.push_str(&format!("<e{name} k='{text}'>{text}</e{name}>"));
        }
        out.push_str("</row>");
    }
    out + "</rows>"
}

#[test]
fn a_record_over_the_memory_share_is_refused_and_a_long_file_is_read() {
    if std::env::var_os(CHILD).is_none() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .args(["--include-ignored", "--nocapture"])
            .env(CHILD, "1")
            .env("IQLEB_MEMORY_BUDGET_MB", "2")
            .output()
            .unwrap();
        assert!(crate::common::passed_one_test(&output), "{output:?}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "long.xml", &records(3000, 12));
    iqleb_core::inspect(&input, None).unwrap();
    let input = write(dir.path(), "large.xml", &records(3, 9000));
    let error = iqleb_core::inspect(&input, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}
