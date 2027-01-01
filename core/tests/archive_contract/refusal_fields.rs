use crate::common::error_fields::required_field as field;
use iqleb_core::archive::{ArchiveError, Refusal};
use iqleb_core::IqlebError;

fn fields(refusal: Refusal) -> Vec<(&'static str, String)> {
    IqlebError::from(ArchiveError::Refused(refusal)).fields()
}

fn names(fields: &[(&'static str, String)]) -> Vec<&'static str> {
    fields.iter().map(|(name, _)| *name).collect()
}

fn path() -> String {
    "in.zip".into()
}

fn output() -> String {
    "out.tar".into()
}

fn entry() -> String {
    "a.txt".into()
}

#[test]
fn every_refusal_names_its_parameters_and_keeps_the_sentence() {
    let refused = super::refusals::cases()
        .into_iter()
        .filter(|(refusal, ..)| !matches!(refusal, Refusal::FidelityLoss { .. }));
    for (refusal, params, ..) in refused {
        let kind = refusal.kind();
        let sentence = refusal.to_string();
        let error = IqlebError::from(ArchiveError::Refused(refusal));
        let fields = error.fields();
        assert_eq!(error.kind(), "archive-refused", "{kind}");
        assert_eq!(field(&fields, "refusal"), kind);
        assert_eq!(field(&fields, "message"), sentence);
        let mut expected = vec!["refusal", "message"];
        expected.extend(params);
        assert_eq!(names(&fields), expected, "{kind}");
    }
}

#[test]
fn parameters_carry_the_values_of_the_sentence() {
    let fields = fields(Refusal::TotalBytes {
        path: path(),
        bytes: 70 << 30,
        limit: 64 << 30,
    });
    assert_eq!(field(&fields, "path"), "in.zip");
    assert_eq!(field(&fields, "size"), "70.0 GiB");
    assert_eq!(field(&fields, "limit"), "64.0 GiB");
    let fields = self::fields(Refusal::SizeMismatch {
        path: path(),
        entry: entry(),
        declared: 3,
        actual: 4,
    });
    assert_eq!(field(&fields, "declared"), "3");
    assert_eq!(field(&fields, "actual"), "4");
}

#[test]
fn a_fidelity_refusal_is_the_shared_fidelity_loss_error() {
    let error = IqlebError::from(ArchiveError::Refused(Refusal::FidelityLoss {
        output: output(),
        kinds: "archive-special-dropped".into(),
    }));
    assert_eq!(error.kind(), "fidelity-loss");
    assert_eq!(field(&error.fields(), "kinds"), "archiveSpecialDropped");
}
