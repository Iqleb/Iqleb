# Part 1 — Generate the fixtures

This page makes the sample images that the later parts convert.

```powershell
cargo xtask gen-sample-images
```

This writes 34 files to `data/test_datasets/images`, which is git-ignored;
regenerate the files rather than keep them. The set is one `sample.<ext>` for
each image extension, `MANIFEST.md`, which says what each file is for, and five
special cases:

| File | What it tests |
|---|---|
| `photo.jpg` | 640×480 gradient with pseudo-noise. A flat color compresses to the same size at quality 1 and 95, so it would make the quality checks look broken |
| `oriented.jpg` | 96×64 with EXIF `Orientation=6`. An upright output is 64×96, so "was the rotation applied?" is answerable from the dimensions alone |
| `animated.gif` | 3 frames. What `frame_count` reports and `--page all` fans out |
| `UPPERCASE.PNG` | Uppercase extension and uppercase stem. NTFS is case-insensitive, so `SAMPLE.PNG` beside `sample.png` would silently be one file |
| `control.docx` | Deliberately malformed DOCX. DOCX offers its five targets (Markdown, plain text, HTML, EPUB, ODT) by extension alone; desktop inspection and an actual conversion attempt must both refuse this fixture safely |
