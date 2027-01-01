use serde_json::Value;

use crate::document_security::SafetyError;

use super::build::{alt_text, clean, joined, Builder};
use super::omission::Omission;

impl Builder<'_> {
    pub(super) fn output(&mut self, output: &Value) -> Result<(), SafetyError> {
        match output.get("output_type").and_then(Value::as_str) {
            Some("stream") => {
                let label = match output.get("name").and_then(Value::as_str) {
                    Some("stderr") => "Errors",
                    _ => "Output",
                };
                let text = self.text(output.get("text"))?;
                self.labelled(label, &text);
                Ok(())
            }
            Some("error") => {
                let traceback = output
                    .get("traceback")
                    .and_then(Value::as_array)
                    .map(|lines| lines.iter().filter_map(Value::as_str).collect::<Vec<_>>())
                    .unwrap_or_default();
                let text = if traceback.is_empty() {
                    let name = joined(output.get("ename"));
                    let value = joined(output.get("evalue"));
                    format!("{name}: {value}")
                } else {
                    traceback.join("\n")
                };
                self.charge(text.len())?;
                self.labelled("Error", &text);
                Ok(())
            }
            Some(kind @ ("execute_result" | "display_data" | "update_display_data")) => {
                let label = if kind == "execute_result" {
                    "Result"
                } else {
                    "Output"
                };
                self.bundle(output.get("data"), label)
            }
            _ => {
                self.record(Omission::OtherOutput);
                Ok(())
            }
        }
    }

    fn labelled(&mut self, label: &str, text: &str) {
        if clean(text).trim().is_empty() {
            return;
        }
        self.label(label);
        self.code(text, "");
    }

    fn bundle(&mut self, data: Option<&Value>, label: &str) -> Result<(), SafetyError> {
        let Some(bundle) = data.and_then(Value::as_object) else {
            self.record(Omission::OtherOutput);
            return Ok(());
        };
        for mime in bundle.keys() {
            match mime.as_str() {
                "text/plain" | "text/markdown" | "image/png" | "image/jpeg" => {}
                "text/html" | "image/svg+xml" => self.record(Omission::ActiveOutput),
                other
                    if other.contains("javascript")
                        || other.starts_with("application/vnd.jupyter.widget") =>
                {
                    self.record(Omission::ActiveOutput)
                }
                _ => self.record(Omission::OtherOutput),
            }
        }
        let plain = self.text(bundle.get("text/plain"))?;
        let image = ["image/png", "image/jpeg"]
            .iter()
            .find_map(|mime| bundle.get(*mime));
        if let Some(data) = image {
            if self.image(data, alt_text(&plain)) {
                return Ok(());
            }
        }
        if let Some(markdown) = bundle.get("text/markdown") {
            let source = self.text(Some(markdown))?;
            return self.markdown(&source);
        }
        self.labelled(label, &plain);
        Ok(())
    }
}
