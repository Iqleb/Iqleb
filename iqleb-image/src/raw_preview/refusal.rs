pub(super) const EXPORT_ADVICE: &str = "export a JPEG or TIFF from your RAW tool";

pub(super) enum Refusal {
    Damaged(String),
    Unsupported(String),
}

pub(super) fn damaged(reason: impl Into<String>) -> Refusal {
    Refusal::Damaged(reason.into())
}

pub(super) fn unsupported(model: &str, reason: &str) -> Refusal {
    Refusal::Unsupported(format!("the {model} {reason}; {EXPORT_ADVICE}"))
}
