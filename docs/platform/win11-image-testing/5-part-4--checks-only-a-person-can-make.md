# Part 4 — Checks only a person can make

These checks need a person to right-click, drag and restart. Record the result of
each line, including "not run". The run of 2026-08-09 did not include this part.

## 1 · The menu appears on every image extension — HUMAN

Open `data\test_datasets\images` in Explorer.

- [ ] Each `sample.<ext>` in the folder (one per image extension;
      `MANIFEST.md` lists them) shows **Convert with Iqleb** in the compact
      right-click menu, not behind "Show more options".
- [ ] `UPPERCASE.PNG` shows it too.
- [ ] `control.docx` shows **Convert with Iqleb** too. Its flyout offers the
      five DOCX targets, not the image targets: **to Markdown, to plain text,
      to HTML, to EPUB, to ODT**. Choosing one refuses this deliberately
      malformed fixture safely.
- [ ] Shift+F10 (or "Show more options") on `sample.png` shows the entry
      exactly once, not duplicated.
- [ ] Opening and closing the menu on the same image 10 to 15 times leaves Explorer
      responsive.

## 2 · The flyout offers the right targets — HUMAN

- [ ] Hovering **Convert with Iqleb** on any image except `.svg`, `.psd`,
      `.psb` and camera RAW opens a flyout listing exactly **to PNG, to JPEG,
      to BMP, to TIFF, to WebP, to GIF, to TGA, to PNM, to QOI, to ICO, to
      ICNS, to PDF**. That is twelve entries, without Parquet, CSV, TSV, JSON,
      JSONL, Excel or Arrow.
- [ ] `sample.psd`, `sample.psb` and the camera RAW samples list the same twelve
      entries, each marked **(beta)**. `sample.svg` lists only **to PNG (beta)**
      and **to PDF (beta)**.
- [ ] The same flyout on a `.csv` lists the tabular targets, **to Markdown
      (beta)** and **to PDF (beta)**, and no image target.
- [ ] Clicking **to WebP** on `sample.png` writes `sample (1).webp` next to it
      within a second or two, because the fixture `sample.webp` exists already and
      is not replaced. The toast is branded **Iqleb**.
- [ ] Multi-select three images, convert — all three convert and exactly
      one aggregate toast appears.
- [ ] Select `sample.png` and `control.docx` together — no Iqleb entry
      appears, because no target serves both files. Record what you see.
- [ ] Select `sample.png` and a `.csv` together — the entry shows one target,
      **to PDF (beta)**. Record what you see.
- [ ] Select a `.csv` and an `.xlsx` together — the entry appears, and its
      flyout lists only the 13 shared targets: **to Parquet, to Arrow IPC, to
      TSV, to PSV, to delimited text, to JSON, to JSONL, to MessagePack, to
      BSON, to CBOR, to OpenDocument (ODS), to Markdown (beta), to PDF
      (beta)**. Each file's own format drops out.

## 3 · Drag-and-drop — HUMAN

`gui-smoke` cannot reach this: it stubs the Tauri host, and the drop handler
lives on the webview's own drag-drop event.

- [ ] Drag `sample.png` onto the window — the file panel shows its dimensions
      and offers the eleven image targets and PDF.
- [ ] Drag `animated.gif` — the panel reports 3 frames.
- [ ] Drag four images at once — the batch list appears with all four.
- [ ] Drag the whole `images` folder — it expands, and `control.docx` is either
      skipped or listed as failed, not silently counted as converted.
- [ ] Drag `control.docx` alone — bounded DOCX inspection recognizes the
      extension, refuses the deliberately malformed package with a structured
      document error, and offers no conversion control.

## 4 · The two controls, per target — HUMAN

Drop `photo.jpg`, open **Inspect**, choose **All**, then step the target
through the image formats and check the settings. ICO and ICNS are not offered for
`photo.jpg`, because neither can hold 640×480 pixels: check these two with
`sample.png`, which has 64×64. Both controls depend on
the target. Otherwise the app would offer lossless output that the engine refuses
after the click, or a quality value that the target ignores:

| Target | Quality slider | Lossless checkbox |
|---|---|---|
| JPG | live, 1–100, default 90 | disabled, "JPG has no lossless mode" |
| GIF | not listed | disabled, "GIF has no lossless mode" |
| WebP | not listed | enabled (8-bit samples are preserved; lossless refuses higher depths) |
| PNG, BMP, TIFF, TGA, PNM, QOI, ICO, ICNS | not listed | enabled |

- [ ] The table above matches what Inspect lists, for all eleven targets.
- [ ] Convert `photo.jpg` → JPG at quality 10, then at 95 — the second file is
      substantially larger.
- [ ] Convert `oriented.jpg` → PNG — the output opens upright (64×96, taller
      than wide) and carries no EXIF.
- [ ] No setting offers to keep or remove camera data. A photo straight from a
      phone or camera, converted to PNG, says **Picture details (EXIF) were
      left out**; `oriented.jpg`, whose EXIF is only its orientation, does not.
- [ ] When the target is an image, no Parquet setting such as **Compression**
      is listed.

## 5 · Settings survive a restart — HUMAN

- [ ] Set target JPG, quality to something distinctive (37), resize the
      window.
- [ ] Close the app completely and reopen it.
- [ ] Target, quality, the window size and the window position all come back.
- [ ] Maximize the window, close the app and reopen it. It opens maximized,
      and restoring it down gives the earlier size and position.
- [ ] Close the app, delete `windowX` and `windowY` from the `settings.json` of
      check D in [Part 3](4-part-3--machine-checks.md), then reopen the app. The
      outer window is centered within the current monitor's work area,
      including its title bar and frame.
- [ ] Close the app, set `windowWidth` and `windowHeight` in `settings.json` larger than
      the monitor's logical work area, then reopen the app. The window is
      reduced to fit and stays inside the work area, above the taskbar.
- [ ] The `settings.json` output of check D now shows `imageQuality: 37`.
