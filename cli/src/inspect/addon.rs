use iqleb_core::{AddonInspection, AddonStream, Provider};

use crate::output::{display_text, out};

pub(super) fn print(found: &AddonInspection, json: bool) -> Result<(), String> {
    if json {
        let text = serde_json::to_string_pretty(found).map_err(|error| error.to_string())?;
        out(format_args!("{text}"));
        return Ok(());
    }
    out(format_args!("Format: {}", display_text(&found.container)));
    if let Provider::Addon {
        id, name, version, ..
    } = &found.provider
    {
        out(format_args!(
            "Read by: {} ({}) {} (add-on)",
            display_text(name),
            display_text(id),
            display_text(version)
        ));
    }
    for stream in &found.streams {
        out(format_args!("  {}", display_text(&line(stream))));
    }
    for note in &found.notes {
        out(format_args!("Note: {}", display_text(note)));
    }
    Ok(())
}

fn line(stream: &AddonStream) -> String {
    let mut parts = vec![stream.kind.to_string()];
    parts.extend(stream.codec.clone());
    if let (Some(width), Some(height)) = (stream.width, stream.height) {
        parts.push(format!("{width}×{height}"));
    }
    parts.extend(
        stream
            .channels
            .map(|channels| format!("{channels} channels")),
    );
    parts.extend(stream.sample_rate.map(|rate| format!("{rate} Hz")));
    parts.extend(
        stream
            .duration_ms
            .map(|duration| format!("{:.1} s", f64::from(duration) / 1000.0)),
    );
    parts.join(", ")
}
