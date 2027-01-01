pub(super) use crate::common::error_fields::field;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, CsvOptions, InputEncoding, IqlebError, OutputFormat};

pub(crate) fn to_tsv(
    name: &str,
    bytes: impl AsRef<[u8]>,
    encoding: Option<InputEncoding>,
) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, bytes);
    let output = dir.path().join("out.tsv");
    let options = ConvertOptions {
        to: OutputFormat::Tsv,
        csv: CsvOptions {
            encoding,
            ..CsvOptions::default()
        },
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

pub(super) fn utf16_le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
