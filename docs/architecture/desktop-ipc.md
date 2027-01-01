# Desktop IPC notes

The window and the Rust side of the desktop app talk through Tauri commands
and events. `src-tauri/src/ipc_contract.rs` renders their names, the error
kinds and the data types into `src/ipc.generated.ts`
(`cargo xtask gen-ipc-contract`); the window imports them from there. This
page records what the generated file cannot say. The commands themselves live
in `src-tauri/src/commands/`.

## Topic guides

| Guide | Covers |
|---|---|
| [`desktop-ipc/app-history-and-files.md`](desktop-ipc/app-history-and-files.md) | `app_info`, `announce`, `third_party_notices`, `take_launch_paths`, `take_launch_result`, the Finder menu, the macOS app life, the history and the single-run guard, `open_update_page`, opening files, the `extras` argument, and saving. |
| [`desktop-ipc/planning-and-conversion.md`](desktop-ipc/planning-and-conversion.md) | `plan_output`, `plan_folder`, `path_kinds`, `convert_plan`, `plan_split`, `plan_pdf_pages`, `choose_output_folder`, island widths, outcome proof, column types, and stage previews. |
