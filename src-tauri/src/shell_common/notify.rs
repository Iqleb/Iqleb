use super::report::BatchSummary;

pub(crate) trait Notifier {
    fn toast(&self, title: &str, body: &str) -> bool;
    fn alert(&self, title: &str, body: &str);
}

pub(crate) fn deliver(summary: &BatchSummary, notifier: &impl Notifier) {
    let shown = notifier.toast(&summary.title, &summary.body);
    if !summary.all_ok && !shown {
        notifier.alert(&summary.title, &summary.body);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) struct RecordingNotifier {
        toast_shown: bool,
        pub(crate) toasts: std::cell::RefCell<Vec<(String, String)>>,
        pub(crate) alerts: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl RecordingNotifier {
        pub(crate) fn new(toast_shown: bool) -> Self {
            RecordingNotifier {
                toast_shown,
                toasts: std::cell::RefCell::new(Vec::new()),
                alerts: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl Notifier for RecordingNotifier {
        fn toast(&self, title: &str, body: &str) -> bool {
            self.toasts
                .borrow_mut()
                .push((title.to_string(), body.to_string()));
            self.toast_shown
        }
        fn alert(&self, title: &str, body: &str) {
            self.alerts
                .borrow_mut()
                .push((title.to_string(), body.to_string()));
        }
    }

    fn summary(all_ok: bool) -> BatchSummary {
        BatchSummary {
            title: "title".to_string(),
            body: "body".to_string(),
            all_ok,
        }
    }

    #[test]
    fn deliver_success_toasts_once_and_never_alerts() {
        let notifier = RecordingNotifier::new(true);
        deliver(&summary(true), &notifier);
        assert_eq!(
            *notifier.toasts.borrow(),
            vec![("title".to_string(), "body".to_string())]
        );
        assert!(notifier.alerts.borrow().is_empty());
    }

    #[test]
    fn deliver_success_with_suppressed_toast_stays_best_effort() {
        let notifier = RecordingNotifier::new(false);
        deliver(&summary(true), &notifier);
        assert_eq!(notifier.toasts.borrow().len(), 1);
        assert!(
            notifier.alerts.borrow().is_empty(),
            "a missed success toast must not escalate to a dialog"
        );
    }

    #[test]
    fn deliver_failure_with_shown_toast_does_not_alert() {
        let notifier = RecordingNotifier::new(true);
        deliver(&summary(false), &notifier);
        assert_eq!(notifier.toasts.borrow().len(), 1);
        assert!(notifier.alerts.borrow().is_empty());
    }

    #[test]
    fn deliver_failure_with_suppressed_toast_falls_back_to_alert() {
        let notifier = RecordingNotifier::new(false);
        deliver(&summary(false), &notifier);
        assert_eq!(notifier.toasts.borrow().len(), 1);
        assert_eq!(
            *notifier.alerts.borrow(),
            vec![("title".to_string(), "body".to_string())],
            "a failure whose toast wasn't shown must reach the user via alert"
        );
    }
}
