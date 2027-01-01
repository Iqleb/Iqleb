use iqleb_core::{ConvertOptions, OutputFormat};

pub fn options_for(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..Default::default()
    }
}

pub fn pdf_options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Pdf,
        ..ConvertOptions::default()
    }
}
