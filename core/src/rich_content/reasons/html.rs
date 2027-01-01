use super::reason_ids;

reason_ids!(HtmlReason {
    AttributeDropped = "html-attribute-dropped",
    BlockQuoteFlattened = "html-block-quote-flattened",
    CodeBlockNormalized = "html-code-block-normalized",
    DefinitionListFlattened = "html-definition-list-flattened",
    EmbeddedContentRemoved = "html-embedded-content-removed",
    EncodingAssumed = "html-encoding-assumed",
    EquationLinear = "html-equation-linear",
    EventAttributeRemoved = "html-event-attribute-removed",
    FormFlattened = "html-form-flattened",
    FormattingPlain = "html-formatting-plain",
    ImageDropped = "html-image-dropped",
    InvalidBytesReplaced = "html-invalid-bytes-replaced",
    LinkNotInert = "html-link-not-inert",
    ListDepthClamped = "html-list-depth-clamped",
    NestedTableFlattened = "html-nested-table-flattened",
    ScriptRemoved = "html-script-removed",
    StyleRemoved = "html-style-removed",
    TableMergedCells = "html-table-merged-cells",
    TemplateRemoved = "html-template-removed",
    ThematicBreakOmitted = "html-thematic-break-omitted",
});
