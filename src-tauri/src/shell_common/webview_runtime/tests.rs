use super::{refuse_failed_start, refuse_without_webview};
use crate::shell_common::notify::tests::RecordingNotifier;
use crate::shell_strings as strings;

#[test]
fn a_missing_runtime_shows_one_native_alert_and_exits_non_zero() {
    let notifier = RecordingNotifier::new(true);
    let code = refuse_without_webview(Err::<String, _>("not found"), &notifier);
    assert_eq!(code, Some(1));
    assert_eq!(
        *notifier.alerts.borrow(),
        vec![(
            strings::WEBVIEW2_MISSING_TITLE.to_string(),
            strings::WEBVIEW2_MISSING_BODY.to_string()
        )]
    );
    assert!(notifier.toasts.borrow().is_empty());
}

#[test]
fn an_installed_runtime_shows_nothing_and_lets_the_app_start() {
    let notifier = RecordingNotifier::new(true);
    let code = refuse_without_webview(Ok::<_, ()>("131.0.2903.70".to_string()), &notifier);
    assert_eq!(code, None);
    assert!(notifier.alerts.borrow().is_empty());
    assert!(notifier.toasts.borrow().is_empty());
}

#[test]
fn a_start_that_fails_shows_the_reason_and_exits_non_zero() {
    let notifier = RecordingNotifier::new(true);
    let code = refuse_failed_start(false, "0x80070002", &notifier);
    assert_eq!(code, Some(1));
    assert_eq!(
        *notifier.alerts.borrow(),
        vec![(
            strings::WEBVIEW2_FAILED_TITLE.to_string(),
            strings::webview2_failed_body("0x80070002")
        )]
    );
    assert!(notifier.alerts.borrow()[0].1.ends_with("0x80070002"));
}

#[test]
fn a_failure_after_the_start_is_not_blamed_on_the_runtime() {
    let notifier = RecordingNotifier::new(true);
    assert_eq!(refuse_failed_start(true, "later", &notifier), None);
    assert!(notifier.alerts.borrow().is_empty());
}

#[test]
fn each_message_names_the_runtime_and_its_offline_installer_and_carries_no_link() {
    for (title, body) in [
        (
            strings::WEBVIEW2_MISSING_TITLE,
            strings::WEBVIEW2_MISSING_BODY.to_string(),
        ),
        (
            strings::WEBVIEW2_FAILED_TITLE,
            strings::webview2_failed_body("reason"),
        ),
    ] {
        assert!(title.contains("WebView2 Runtime"), "{title}");
        assert!(body.contains("Microsoft Edge WebView2 Runtime"), "{body}");
        assert!(body.contains("Evergreen Standalone Installer"), "{body}");
        assert!(!body.contains("://") && !body.contains("www."), "{body}");
    }
}
