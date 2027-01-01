use iqleb_core::{allowed_outputs, route_maturity, InputFormat, Maturity, OutputFormat};

#[test]
fn every_deck_extension_reaches_pdf_png_and_jpg_as_beta_routes() {
    for extension in ["pptx", "ppsx", "potx"] {
        let input = InputFormat::from_extension(extension).unwrap();
        assert_eq!(
            allowed_outputs(input),
            &[OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Pdf],
            ".{extension}"
        );
        for output in [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Pdf] {
            assert_eq!(
                route_maturity(input, output),
                Some(Maturity::Beta),
                ".{extension} {output:?}"
            );
        }
    }
}
