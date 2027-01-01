use super::Notifier;
use crate::shell_strings as strings;

pub(crate) fn refuse_without_webview<V, E>(
    webview_version: Result<V, E>,
    notifier: &impl Notifier,
) -> Option<i32> {
    if webview_version.is_ok() {
        return None;
    }
    notifier.alert(
        strings::WEBVIEW2_MISSING_TITLE,
        strings::WEBVIEW2_MISSING_BODY,
    );
    Some(1)
}

pub(crate) fn refuse_failed_start(
    started: bool,
    reason: &str,
    notifier: &impl Notifier,
) -> Option<i32> {
    if started {
        return None;
    }
    notifier.alert(
        strings::WEBVIEW2_FAILED_TITLE,
        &strings::webview2_failed_body(reason),
    );
    Some(1)
}

#[cfg(test)]
mod tests;
