use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

use crate::error::{internal_error, AppError};
use crate::known_folders::KnownFolders;

#[tauri::command]
pub(crate) async fn choose_output_folder(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, AppError> {
    let dialog = app.dialog().file().set_parent(&window);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(internal_error)?;
    let Some(folder) = picked.and_then(|folder| folder.into_path().ok()) else {
        return Ok(None);
    };
    app.state::<KnownFolders>().record(&folder);
    Ok(Some(folder.display().to_string()))
}
