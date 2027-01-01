use std::sync::atomic::{AtomicBool, Ordering};

use super::SystemNotifier;
use crate::shell_common::refuse_failed_start;

static STARTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn alert_when_the_start_fails() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        let started = STARTED.load(Ordering::Relaxed);
        let payload = panic.payload();
        let reason = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if let Some(code) = refuse_failed_start(started, reason, &SystemNotifier) {
            std::process::exit(code);
        }
    }));
}

pub(crate) fn mark_started() {
    STARTED.store(true, Ordering::Relaxed);
}
