# Open

This page describes what Open does on Linux, and what happens when no application is registered for the file type.

Open runs `xdg-open` on the canonical absolute path of the file, so a file whose name starts with `-` is never read as an option (`xdg-open` does not accept `--`). The result depends on the desktop's file associations. Iqleb polls the command for at most 1.5 seconds, because it runs on the main thread:

| Within 1.5 seconds | Result |
|---|---|
| `xdg-open` exits with 0 | Success |
| `xdg-open` is still running | Success; a background thread waits for it to end |
| `xdg-open` exits with another status, or does not start | The localized `no-application` error ("No application to open this file") |

Status 3 means that no application is registered for the file type, which is common for `.parquet`, `.arrow`, `.avro` and `.orc`.

macOS and Windows use their native function.
