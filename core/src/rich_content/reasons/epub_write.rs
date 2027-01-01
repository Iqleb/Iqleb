use super::reason_ids;

reason_ids!(EpubWriteReason {
    ControlRemoved = "epub-write-control-removed",
    FixedPagesOmitted = "epub-write-fixed-pages-omitted",
    HeadersFootersOmitted = "epub-write-headers-footers-omitted",
    ImageEmpty = "epub-write-image-empty",
    ImageMismatched = "epub-write-image-mismatched",
    ImageOmitted = "epub-write-image-omitted",
    ImageTransformOmitted = "epub-write-image-transform-omitted",
    InlineImageOmitted = "epub-write-inline-image-omitted",
    LinkInert = "epub-write-link-inert",
    ListMarkerChanged = "epub-write-list-marker-changed",
    TextStyleOmitted = "epub-write-text-style-omitted",
});
