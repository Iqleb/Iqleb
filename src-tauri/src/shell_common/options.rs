use iqleb_core::{ConvertOptions, CsvOptions, ImageOptions, OutputFormat};

pub(crate) fn shell_convert_options(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        csv: CsvOptions {
            detect_delimiter: true,
            detect_encoding: true,
            all_strings: matches!(
                to,
                OutputFormat::Csv
                    | OutputFormat::Tsv
                    | OutputFormat::Psv
                    | OutputFormat::DelimitedText
            ),
            ..Default::default()
        },
        image: ImageOptions::default().with_strip_metadata(true),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
