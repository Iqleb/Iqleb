use super::support::*;
use iqleb_core::rich_content::MailKind;

#[test]
fn an_empty_boundary_parameter_is_refused_as_unusable() {
    let (code, message) = refusal(
        message("Content-Type: multipart/mixed; boundary=\"\"\n", "text\n"),
        MailKind::Eml,
    );
    assert_eq!(code, "malformed");
    assert!(message.contains("no usable boundary"), "{message}");
}
