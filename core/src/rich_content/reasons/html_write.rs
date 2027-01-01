use super::reason_ids;

reason_ids!(HtmlWriteReason {
    ControlRemoved = "html-write-control-removed",
    FixedPagesOmitted = "html-write-fixed-pages-omitted",
    HeadersFootersOmitted = "html-write-headers-footers-omitted",
    ImageEmpty = "html-write-image-empty",
    ImageMismatched = "html-write-image-mismatched",
    ImageOmitted = "html-write-image-omitted",
    ImageTransformOmitted = "html-write-image-transform-omitted",
    InlineImageOmitted = "html-write-inline-image-omitted",
    LinkInert = "html-write-link-inert",
    ListMarkerChanged = "html-write-list-marker-changed",
    MetadataOmitted = "html-write-metadata-omitted",
    TextStyleOmitted = "html-write-text-style-omitted",
});
