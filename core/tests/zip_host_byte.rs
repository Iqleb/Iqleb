use crate::common::zip_hosts::made_by_hosts;
use crate::common::{convert_to, write_file};
use iqleb_core::OutputFormat;

#[test]
fn every_written_package_entry_names_the_unix_host_on_any_build_host() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = write_file(dir.path(), "t.md", "# Title\n\nText.\n");
    let csv = write_file(dir.path(), "t.csv", "a,b\n1,x\n");
    for (input, to) in [
        (&markdown, OutputFormat::Odt),
        (&markdown, OutputFormat::Epub),
        (&csv, OutputFormat::Xlsx),
    ] {
        let hosts = made_by_hosts(&convert_to(input, to));
        assert!(hosts.iter().all(|host| *host == 3), "{to:?}: {hosts:?}");
    }
}
