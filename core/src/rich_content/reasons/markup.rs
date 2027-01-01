use super::reason_ids;

reason_ids!(MarkupReason {
    BlockFlattened = "markup-block-flattened",
    CodeBlockNormalized = "markup-code-block-normalized",
    ConditionalDropped = "markup-conditional-dropped",
    DefinitionDropped = "markup-definition-dropped",
    HeadingLevelClamped = "markup-heading-level-clamped",
    ImageReferenced = "markup-image-referenced",
    IncludeDropped = "markup-include-dropped",
    LinkUnsafe = "markup-link-unsafe",
    MacroDropped = "markup-macro-dropped",
    RawDropped = "markup-raw-dropped",
    ReferenceLiteral = "markup-reference-literal",
    ScriptFormattingPlain = "markup-script-formatting-plain",
    SourceKept = "markup-source-kept",
    TableSimplified = "markup-table-simplified",
    ThematicBreakOmitted = "markup-thematic-break-omitted",
});
