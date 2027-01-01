use super::reason_ids;

reason_ids!(MailReason {
    AttachmentsListed = "mail-attachments-listed",
    CharsetAssumed = "mail-charset-assumed",
    CharsetUnsupported = "mail-charset-unsupported",
    EncodingUnknown = "mail-encoding-unknown",
    EndsEarly = "mail-ends-early",
    HeaderMalformed = "mail-header-malformed",
    InlineImagesCounted = "mail-inline-images-counted",
    InvalidBytesReplaced = "mail-invalid-bytes-replaced",
    MessageUnreadable = "mail-message-unreadable",
    SignatureNotVerified = "mail-signature-not-verified",
});
