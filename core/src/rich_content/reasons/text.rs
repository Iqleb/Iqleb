use super::reason_ids;

reason_ids!(TextReason {
    ContentLeftOut = "content-left-out",
    ControlRemoved = "text-control-removed",
    ControlRemovedAtLine = "text-control-removed-at-line",
    ControlRemovedOnPage = "text-control-removed-on-page",
    ControlRemovedOnPages = "text-control-removed-on-pages",
    CarriageReturnReplaced = "text-carriage-return-replaced",
    CarriageReturnReplacedAtLine = "text-carriage-return-replaced-at-line",
    CarriageReturnReplacedOnPage = "text-carriage-return-replaced-on-page",
    CarriageReturnReplacedOnPages = "text-carriage-return-replaced-on-pages",
    HeadersFootersOmitted = "text-headers-footers-omitted",
    DocumentFormattingFlattened = "text-document-formatting-flattened",
});
