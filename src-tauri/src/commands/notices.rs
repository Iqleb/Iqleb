const THIRD_PARTY_NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.md");

#[tauri::command]
pub(crate) fn third_party_notices() -> &'static str {
    THIRD_PARTY_NOTICES
}

#[cfg(test)]
mod tests;
