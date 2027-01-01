use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SafetyCode {
    Cancelled,
    TimedOut,
    LimitExceeded,
    Malformed,
    UnsafePath,
    ExternalResource,
    ActiveContent,
    Encrypted,
    UnsupportedFeature,
    UnsupportedContent,
    ParserPanic,
    Io,
}

impl SafetyCode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed-out",
            Self::LimitExceeded => "limit-exceeded",
            Self::Malformed => "malformed",
            Self::UnsafePath => "unsafe-path",
            Self::ExternalResource => "external-resource",
            Self::ActiveContent => "active-content",
            Self::Encrypted => "encrypted",
            Self::UnsupportedFeature => "unsupported-feature",
            Self::UnsupportedContent => "unsupported-content",
            Self::ParserPanic => "parser-panic",
            Self::Io => "io",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SafetyError {
    code: SafetyCode,
    stage: &'static str,
    resource: Option<&'static str>,
    observed: Option<u64>,
    limit: Option<u64>,
    target: Option<String>,
    detail: String,
}

impl SafetyError {
    pub(crate) fn new(code: SafetyCode, stage: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            stage,
            resource: None,
            observed: None,
            limit: None,
            target: None,
            detail: detail.into(),
        }
    }

    pub(crate) fn damaged_stream(stage: &'static str, error: &std::io::Error) -> Self {
        let detail = if error.raw_os_error().is_some() {
            error.to_string()
        } else {
            "a compressed part of the package is damaged and cannot be read".to_owned()
        };
        Self::new(SafetyCode::Malformed, stage, detail)
    }

    pub(crate) fn limit(
        stage: &'static str,
        resource: &'static str,
        observed: u64,
        limit: u64,
    ) -> Self {
        Self {
            resource: Some(resource),
            observed: Some(observed),
            limit: Some(limit),
            ..Self::new(
                SafetyCode::LimitExceeded,
                stage,
                format!("{resource} is {observed}, above the {limit} limit"),
            )
        }
    }

    pub(crate) fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub(crate) fn target(
        code: SafetyCode,
        stage: &'static str,
        target: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            target: Some(target.into()),
            ..Self::new(code, stage, detail)
        }
    }

    pub(crate) const fn code(&self) -> SafetyCode {
        self.code
    }

    pub(crate) const fn stage(&self) -> &'static str {
        self.stage
    }

    #[cfg(test)]
    pub(crate) const fn resource(&self) -> Option<&'static str> {
        self.resource
    }

    #[cfg(test)]
    pub(crate) const fn observed(&self) -> Option<u64> {
        self.observed
    }

    #[cfg(test)]
    pub(crate) const fn limit_value(&self) -> Option<u64> {
        self.limit
    }

    pub(crate) fn target_value(&self) -> Option<&str> {
        self.target.as_deref()
    }

    pub(crate) fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for SafetyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at {}: {}",
            self.code.as_str(),
            self.stage,
            self.detail
        )
    }
}

impl std::error::Error for SafetyError {}

pub(super) fn charge(
    total: &mut u64,
    additional: u64,
    limit: u64,
    stage: &'static str,
    resource: &'static str,
) -> Result<(), SafetyError> {
    *total = total
        .checked_add(additional)
        .ok_or_else(|| SafetyError::limit(stage, resource, u64::MAX, limit))?;
    if *total > limit {
        return Err(SafetyError::limit(stage, resource, *total, limit));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
