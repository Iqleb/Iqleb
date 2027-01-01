use crate::common::{run_args, stdout_of};

#[test]
fn the_input_encoding_help_names_every_input_it_reads_and_the_detection() {
    for command in ["convert", "inspect"] {
        let help = stdout_of(&run_args(&[command, "--help"]));
        let words = help
            .split("--input-encoding <INPUT_ENCODING>")
            .nth(1)
            .and_then(|rest| rest.split("Possible values").next())
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for said in [
            "CSV/TSV/PSV/TXT/FWF, DBF, Shapefile, SAS transport, and captions",
            "(SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD, TTML)",
            "gbk and big5 (not for DBF, Shapefile or SAS transport)",
            "is read as windows-1252 or windows-1256 when its bytes show which",
        ] {
            assert!(words.contains(said), "{command}: {words}");
        }
    }
}
