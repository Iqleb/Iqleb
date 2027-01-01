pub(super) fn logical_size(physical: tauri::PhysicalSize<u32>, scale: f64) -> (f64, f64) {
    (
        physical.width as f64 / scale,
        physical.height as f64 / scale,
    )
}

#[cfg(test)]
mod tests;
