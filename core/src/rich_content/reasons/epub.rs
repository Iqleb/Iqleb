use super::reason_ids;

reason_ids!(EpubReason {
    BlockQuoteFlattened = "epub-block-quote-flattened",
    EmbeddedObjectOmitted = "epub-embedded-object-omitted",
    FormOmitted = "epub-form-omitted",
    ImageFormatOmitted = "epub-image-format-omitted",
    ImageInCellOmitted = "epub-image-in-cell-omitted",
    ImageMissing = "epub-image-missing",
    ImageTooLargeOmitted = "epub-image-too-large-omitted",
    LinkUnsafeOmitted = "epub-link-unsafe-omitted",
    MathOmitted = "epub-math-omitted",
    MediaOmitted = "epub-media-omitted",
    NestedTableFlattened = "epub-nested-table-flattened",
    RemoteImageOmitted = "epub-remote-image-omitted",
    RemoteResourceIgnored = "epub-remote-resource-ignored",
    ScriptOmitted = "epub-script-omitted",
    SpineItemSkipped = "epub-spine-item-skipped",
    StyleOmitted = "epub-style-omitted",
    SvgOmitted = "epub-svg-omitted",
    TableSpanFlattened = "epub-table-span-flattened",
    TextFormattingPlain = "epub-text-formatting-plain",
});
