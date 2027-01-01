use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::support::*;

const SOURCE: &str = "id,name,amount,day,flag
1,Ana é,1.5,2024-01-31,true
2,\"x, y\",-20,2023-12-01,false
3,=1+1,0.1,2000-02-29,true
4,00123,12345678901234567890,1999-12-31,
5,\"two
lines\",7,2024-02-29,true
6,مرحبا,,,false
";

#[test]
#[ignore]
fn soffice_reads_every_xlsx_cell_as_the_source_has_it() {
    let xlsx = place("xlsx");
    let source = xlsx.directory().join("source.csv");
    std::fs::write(&source, SOURCE).expect("write the source");
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..ConvertOptions::default()
    };
    convert(&source, &xlsx.path, &options, |_| {}).expect("the source converts");
    let cells = soffice_convert_to(&xlsx, "csv:Text - txt - csv (StarCalc):44,34,76", "csv");
    let expected = SOURCE.replace(",true", ",TRUE").replace(",false", ",FALSE");
    assert_eq!(cells.replace("\r\n", "\n"), expected);
}
