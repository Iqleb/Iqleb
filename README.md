<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset=".github/assets/logo-still.webp">
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-dark.webp">
    <img src=".github/assets/logo-light.webp" width="400" alt="">
  </picture>
</p>

<h1 align="center">Iqleb</h1>

<p align="center">
  <b>Convert files on your own computer. Nothing is uploaded.</b><br>
  Parquet to Excel, CSV to Parquet, images, documents, audio, video and more.<br>
  One desktop app and one command line, for Windows, macOS and Linux.
</p>

<p align="center">
  <a href="https://iqleb.com/">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#what-it-converts">What it converts</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="#get-help">Get help</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset=".github/assets/app-dark.png">
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/demo-dark.webp">
    <img src=".github/assets/demo-light.webp" width="860" alt="The Iqleb desktop app previews a Parquet file with 48,210 rows, for conversion to XLSX. The moving version also turns a PNG picture into a JPG and converts four files together.">
  </picture>
</p>

Someone sends you a `.parquet` file and Excel won't open it. Iqleb shows you what is inside and turns it into an `.xlsx` workbook. It needs no Python, Java, Office or LibreOffice.

The same program converts ten families of files. The app and the command line share one engine, written in Rust.

## Why Iqleb

- **Your files stay with you.** Iqleb has no upload, account, telemetry or automatic update, and its own code never uses the network. [How this is checked](SECURITY.md), and what the checks do not cover.
- **It tells you about losses it knows of.** A converted file can hold less than the original. Iqleb prints [notes](docs/reference/notes.md) about that, and `--fail-on-loss` refuses such a conversion [where the option applies](docs/architecture/public-promises.md#loss-and---fail-on-loss).
- **It does not cut a table short.** An Excel sheet ends at 1,048,575 rows below its header. Iqleb refuses a longer table, or [splits it over several sheets](docs/reference/text-to-excel.md) if you ask.
- **It does not overwrite by surprise.** The command line replaces a file only with `--overwrite`. The app picks a free name unless you choose to replace.
- **It fits into scripts.** Batches, pipes, dry runs, `--json` reports and fixed [exit codes](docs/reference/cli/execution-and-planning.md#exit-codes).

## What it converts

| Family | Examples |
|---|---|
| Tables | Parquet, Excel, CSV, JSON, Arrow, ORC, Avro, SQLite, ODS, Stata |
| Images | PNG, JPEG, WebP, TIFF, GIF, SVG, ICO, Photoshop, previews of camera RAW files |
| Documents | Word, Markdown, HTML, EPUB, ODT, PDF, RTF, Jupyter notebooks |
| Slides | PowerPoint and OpenDocument decks to PDF and images |
| Audio | WAV, AIFF, FLAC, Apple Lossless, and MP3 and Ogg as input |
| Video | MP4, MOV, MKV, WebM: a new container, or the sound alone |
| Captions | SRT, WebVTT, ASS, TTML, LRC |
| Archives | ZIP, 7z, TAR, ISO, CAB, and comic books to PDF |
| Fonts | TTF, OTF, WOFF, WOFF2 |
| 3D models | STL, OBJ, PLY |

Not every format converts to every other one, and some conversions are [beta](docs/reference/beta-routes.md): all of those for slides, video, fonts and 3D models, for example. [Supported conversions](#supported-conversions) has the full list.

## Install

Get the installer for your system from the [releases page](https://github.com/Iqleb/Iqleb/releases):

| System | File |
|---|---|
| Windows 11 (x64) | `Iqleb_<version>_x64-setup.exe` |
| macOS 13 or later (Apple silicon and Intel) | `Iqleb_<version>_universal.dmg` |
| Debian and Ubuntu (x64) | `Iqleb_<version>_amd64.deb` |

The same page holds the command line alone for each system. If it lists no release yet, build Iqleb from source.

The Windows files are not signed, so Windows may warn you before it runs them. A PC with Smart App Control turned on may refuse to run them. [How to check a download](docs/engineering/releases/verification-and-signing.md#verifying-the-checksums).

<details>
<summary><b>Build from source</b></summary>

<br>

You need [Git](https://git-scm.com), [Rust](https://rustup.rs), a C compiler (on macOS `xcode-select --install`, on Windows the Visual Studio Build Tools) and an internet connection for the dependencies.

```sh
git clone https://github.com/Iqleb/Iqleb
cd Iqleb
cargo install --path cli --locked
```

This puts `iqleb` in Cargo's `bin` folder, which rustup normally adds to your `PATH`. The build took 14 minutes and 1.2 GB on a Linux machine with 4 processor cores. On Windows 11, Smart App Control can [block the Rust tools](docs/platform/windows-smart-app-control.md).

- Update: run `git pull` and the install command again.
- Remove: run `cargo uninstall iqleb-cli`.
- Report a problem: name the commit (`git rev-parse HEAD`), because every build prints `iqleb 0.1.0`.

For the desktop app, install the [prerequisites](CONTRIBUTING.md#prerequisites) except `strace`, which the build does not need. Then run `pnpm install` and `cargo xtask run desktop --release`. This starts the app from `target/release/iqleb-app`; it does not install it.

</details>

## Quick start

**In the app:** drop a file on the window, choose a format, press **Convert**. The new file appears next to the original. On Windows you can also [right-click a file](docs/platform/windows-context-menu.md) in Explorer.

**On the command line:** look inside a file, then convert it.

```console
$ iqleb inspect orders.parquet
format:  Parquet
rows:    4
columns: 5
stats:   whole file, from Parquet metadata (4 rows)

  name        type     nulls  distinct  min          max
  ----------  -------  -----  --------  -----------  ----------
  order_id    integer      0         —  1001         1004
  customer    string       0         —  Jonas Weber  Omar Saleh
  city        string       0         —  Graz         Vienna
  ordered_on  date         0         —  2026-11-02   2026-11-05
  amount      float        0         —  48.0         310.25

sample (4 rows):
  1001 | Lina Haddad | Vienna | 2026-11-02 | 129.5
  1002 | Omar Saleh | Graz | 2026-11-02 | 48.0
  1003 | Mia Novak | Linz | 2026-11-03 | 310.25
  1004 | Jonas Weber | Vienna | 2026-11-05 | 75.9

$ iqleb convert orders.parquet --to xlsx
orders.parquet → orders.xlsx (4 rows)
```

More commands to start from:

```sh
iqleb convert orders.csv --to parquet
iqleb convert *.parquet --to xlsx --output-dir excel
iqleb convert photo.png --to jpg --quality 85
iqleb convert notes.md --to docx
iqleb convert interview.srt --to vtt
iqleb formats
```

`iqleb formats` lists every input with its outputs. The [command-line reference](docs/reference/cli.md) has all options.

## Status

Version 0.1.0 is the first release. [Public promises](docs/architecture/public-promises.md) says what stays the same from then on. Beta conversions can change in any release.

The app speaks English, Arabic (right to left), Spanish, French, German, Italian, Dutch, Polish, Brazilian Portuguese, Japanese, Korean and Simplified Chinese.

### What can go wrong

- **Guessed types.** In CSV and other text files Iqleb guesses column types, so `1.50` becomes `1.5` without a note. `--all-strings` keeps the text as it is.
- **Guessed encodings.** Letters can be wrong in a text file that is not UTF-8. Set the encoding with `--input-encoding` when you know it.
- **Losses without a note.** Iqleb does not report every loss, and some damaged files convert without an error.
- **Memory and disk.** Large files need space in the temporary folder, and Iqleb can refuse a file for lack of memory.
- **Files you don't trust.** They are read with your user rights, without a sandbox.

[The full list](docs/reference/what-can-go-wrong.md) has the details.

## What Iqleb is not

- **Not an editor.** It does not edit, filter or sort values, or crop, resize or filter images and video.
- **Not a query tool.** It runs no SQL or scripts, and it does not write partitioned Hive datasets.
- **Not a video encoder.** It [copies video streams](docs/reference/formats/video.md) into a new container and never encodes or decodes them.
- **Not a Word-to-PDF printer.** Word, ODT and Markdown documents do not convert to PDF.
- **No HEIC, and no encoding to MP3 or AAC.** It can copy MP3 and AAC sound from a video unchanged where the target can hold it.

[Unsupported and beta formats](docs/reference/formats/unsupported-and-beta.md) gives the reasons.

## Documentation

| Page | What it is for |
|---|---|
| [Turn a large text file into an Excel workbook](docs/reference/text-to-excel.md) | A step-by-step guide for the app and the command line |
| [Command-line reference](docs/reference/cli.md) | Options, batches, pipes and `--json` |
| [Formats](docs/reference/README.md) | The rules and limits of each family |
| [Windows](docs/platform/windows-context-menu.md), [Linux](docs/platform/linux.md), [macOS](docs/platform/macos.md) | The right-click menu, packages and file-manager actions |
| [Add-ons](docs/reference/add-ons/README.md) | Formats from separate programs, on Linux x64 from the command line; none is offered yet |
| [Rust library `iqleb-core`](docs/reference/library.md) | A preview with no stability promise before 1.0, not published yet |
| [How Iqleb is built](docs/how-iqleb-is-built.md) | What AI wrote, what the maintainer checked, and how to report a wrong result |
| [Contributing](CONTRIBUTING.md) | How to build, test and propose a change |
| [All documentation](docs/README.md) | The full index |
| [Documentation on iqleb.com](https://iqleb.com/docs) | Guides and tutorials on the website |

## Get help

- **A wrong result, an idea or a question:** use one of the [short forms](https://github.com/Iqleb/Iqleb/issues/new/choose), in any language. They are public, so do not attach private files. `iqleb inspect --structure <file>` prints a [report without names or values](SECURITY.md#sharing-a-structure-report) that you can add.
- **No GitHub account:** [write to us](https://iqleb.com/contact).
- **A security problem,** or a file that makes Iqleb crash, hang or use far too much memory: [report it privately](SECURITY.md#reporting-a-vulnerability), not in a public issue.

## About

The name Iqleb (إقلب) comes from the Arabic verb for "flip" or "turn over".

AI coding agents wrote Iqleb's code. [How Iqleb is built](docs/how-iqleb-is-built.md) says what the maintainer decided and checked, and what nobody has checked.

The code is under the [MIT License](LICENSE), which gives no warranty. The packages, fonts and interface icons it includes keep their own licenses: see the [third-party notices](THIRD-PARTY-NOTICES.md). [What Iqleb does not promise](docs/legal/README.md#what-iqleb-does-not-promise) covers patents and names.

## Supported conversions

Most conversions stay within one family. Some cross over, such as images or tables to PDF, video to audio, or slides to images. The outputs of a row are not open to every input of that row: `iqleb formats` lists every input with its outputs, and for documents the [document table](docs/reference/formats/documents.md#supported-formats--conversion-directions) does.

<details>
<summary><b>Every input and output format</b></summary>

<br>

| Family | Input formats | Output formats |
|---|---|---|
| **Tabular** | `.arrow`, `.feather`, `.avro` *(read-only)*, `.bson`, `.cbor`, `.csv`, `.dbf` *(read-only)*, `.fwf` *(read-only)*, `.geojson` *(beta)*, `.gpkg` *(read-only, beta)*, `.gpx` *(beta)*, `.ical` *(read-only)*, `.icalendar` *(read-only)*, `.ics` *(read-only)*, `.json`, `.jsonl`, `.ndjson`, `.kml` *(beta)*, `.kmz` *(beta)*, `.mpk`, `.msgpack`, `.ods`, `.orc` *(read-only)*, `.parquet`, `.psv`, `.shp` *(read-only, beta)*, `.db` *(read-only)*, `.sqlite` *(read-only)*, `.sqlite3` *(read-only)*, `.dta` *(read-only)*, `.tsv`, `.txt`, `.vcard` *(read-only)*, `.vcf` *(read-only)*, `.xls` *(read-only)*, `.xlsb` *(read-only)*, `.xlam` *(read-only)*, `.xlsm` *(read-only)*, `.xlsx`, `.xltm` *(read-only)*, `.xltx` *(read-only)*, `.xml` *(read-only)*, `.xpt` *(read-only, beta)* | `.parquet`, `.csv`, `.tsv`, `.psv`, `delimited-text`, `.json`, `.jsonl`, `.msgpack`, `.bson`, `.cbor`, `.xlsx`, `.ods`, `.arrow`, `.markdown` *(beta)*, `.pdf` *(beta)*, `.geojson` *(beta)*, `.gpx` *(beta)*, `.kml` *(beta)*, `.kmz` *(beta)* |
| **Images** | `.bmp`, `.gif`, `.icns`, `.ico`, `.jfif`, `.jpeg`, `.jpg`, `.png`, `.pam`, `.pbm`, `.pgm`, `.pnm`, `.ppm`, `.psb` *(read-only, beta)*, `.psd` *(read-only, beta)*, `.qoi`, `.cr2` *(read-only, beta)*, `.cr3` *(read-only, beta)*, `.dng` *(read-only, beta)*, `.nef` *(read-only, beta)*, `.nrw` *(read-only, beta)*, `.pef` *(read-only, beta)*, `.srw` *(read-only, beta)*, `.svg` *(read-only, beta)*, `.tga`, `.tif`, `.tiff`, `.webp` | `.png`, `.jpg`, `.bmp`, `.tiff`, `.webp`, `.gif`, `.tga`, `.pnm`, `.qoi`, `.ico`, `.icns`, `.pdf` |
| **Documents** | `.adoc` *(read-only, beta)*, `.asciidoc` *(read-only, beta)*, `.docx`, `.eml` *(read-only, beta)*, `.epub`, `.fb2` *(read-only)*, `.fb2.zip` *(read-only)*, `.htm`, `.html`, `.ipynb` *(read-only)*, `.markdown`, `.md`, `.mbox` *(read-only, beta)*, `.odt`, `.pdf`, `.txt`, `.rst` *(read-only, beta)*, `.rtf` *(read-only)*, `.rtfd` *(read-only, beta)*, `.textclipping` *(read-only, beta)* | `.docx`, `.markdown`, `plain-text`, `.html`, `.epub`, `.odt`, `.parquet` *(beta)*, `.arrow` *(beta)*, `.csv` *(beta)*, `.tsv` *(beta)*, `.psv` *(beta)*, `.json` *(beta)*, `.jsonl` *(beta)*, `.xlsx` *(beta)*, `.ods` *(beta)*, `.pptx` *(beta)* |
| **Audio** | `.aif`, `.aifc`, `.aiff`, `.au` *(beta)*, `.snd` *(beta)*, `.caf` *(beta)*, `.flac` *(beta)*, `.m4a` *(beta)*, `.mp3` *(read-only, beta)*, `.oga` *(read-only, beta)*, `.ogg` *(read-only, beta)*, `.wav`, `.wave` | `.wav`, `.aiff`, `.flac` *(beta)*, `.m4a` *(beta)*, `.caf` *(beta)*, `.au` *(beta)* |
| **Video** | `.m4v` *(beta)*, `.mkv` *(beta)*, `.mov` *(beta)*, `.mp4` *(beta)*, `.mpeg` *(read-only, beta)*, `.mpg` *(read-only, beta)*, `.vob` *(read-only, beta)*, `.m2ts` *(read-only, beta)*, `.mts` *(read-only, beta)*, `.ts` *(read-only, beta)*, `.3g2` *(beta)*, `.3gp` *(beta)*, `.webm` *(beta)* | `.wav` *(beta)*, `.aiff` *(beta)*, `.flac` *(beta)*, `.m4a` *(beta)*, `.caf` *(beta)*, `.au` *(beta)*, `.mp4` *(beta)*, `.mov` *(beta)*, `.mkv` *(beta)*, `.webm` *(beta)*, `.3gp` *(beta)*, `.3g2` *(beta)*, `.m4v` *(beta)* |
| **Captions** | `.ass`, `.lrc`, `.sub`, `.sbv`, `.srt`, `.ssa`, `.dfxp`, `.ttml`, `.vtt` | `plain-text`, `.srt`, `.vtt`, `.ass`, `.ssa`, `.ttml`, `.sbv`, `microdvd`, `.lrc` |
| **Archives** | `.cab` *(read-only, beta)*, `.cb7` *(read-only)*, `.cbz` *(read-only)*, `.iso` *(read-only, beta)*, `.lz4`, `.7z`, `.tar`, `.tbz2`, `.tgz`, `.txz`, `.tzst`, `.zip` | `.zip`, `.tar`, `.7z`, `.tar.gz`, `.pdf`, `.tar.zst`, `.tar.xz`, `.tar.bz2`, `.gz`, `.zst`, `.xz`, `.bz2`, `.lz4` |
| **Fonts** | `.eot` *(read-only, beta)*, `.otc` *(read-only, beta)*, `.otf` *(beta)*, `.ttc` *(read-only, beta)*, `.ttf` *(beta)*, `.woff` *(beta)*, `.woff2` *(beta)* | `.ttf` *(beta)*, `.otf` *(beta)*, `.woff` *(beta)*, `.woff2` *(beta)* |
| **Models** | `.obj` *(beta)*, `.ply` *(beta)*, `.stl` *(beta)* | `.stl` *(beta)*, `.obj` *(beta)*, `.ply` *(beta)* |
| **Decks** | `.fodp` *(read-only, beta)*, `.odp` *(read-only, beta)*, `.potm` *(refused, beta)*, `.potx` *(beta)*, `.ppsm` *(refused, beta)*, `.ppsx` *(beta)*, `.pptm` *(refused, beta)*, `.pptx` *(beta)* | `.png` *(beta)*, `.jpg` *(beta)*, `.pdf` *(beta)*, `.pptx` *(beta)* |

*(beta)* means that every route of that entry is beta. An entry that mixes stable and beta routes has no mark; `iqleb formats` shows the tier of each route. *(read-only)* means that Iqleb reads the format but does not write it itself. An extension without that mark can still be one that Iqleb only reads: it reads `.potx` and `.ppsx`, for example, but writes only `.pptx`. *(refused)* means that Iqleb recognizes the file but does not convert it. A [test](cli/tests/readme_matrix.rs) compares the extensions, outputs and beta marks of this table with `iqleb formats --json`; it does not check the read-only and refused marks.

- Compressed files: a `.csv`, `.tsv`, `.psv`, `.txt`, `.json`, `.jsonl` or `.ndjson` file inside `.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` or `.lzma` is read directly. To convert another data or document file inside these, such as `source.parquet.gz`, extract it first. See [compression](docs/reference/formats/tabular/compression.md).
- Archives: `.gz`, `.zst`, `.zstd`, `.bz2` and `.xz` files, and `.tar` files compressed with them, are also inputs.
- Tabular: `.fwf` files need `--fixed-widths` with the column layout; with it, `.txt` and `.dat` files are read the same way. `--from html-tables` with `-o` reads the tables of an HTML page.
- Documents: `plain-text` is the `.txt` output; `markdown` is `.md`.
- Images: `.svg` goes only to `.png` and `.pdf`. `.psd` and `.psb` give the flattened picture. Camera RAW files (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) give the camera's embedded preview, not the sensor data.
- Audio: Iqleb reads and writes `.m4a` with Apple Lossless (ALAC) sound, not AAC. The one exception is the AAC sound of a video, which is copied unchanged into an `.m4a` file.
- Decks: `.pptm`, `.ppsm` and `.potm` are refused because these types can hold macros.

</details>

The limits of each family: [tabular](docs/reference/formats/tabular.md), [images](docs/reference/formats/images.md), [documents](docs/reference/formats/documents.md), [audio](docs/reference/formats/audio.md), [video](docs/reference/formats/video.md), [captions](docs/reference/formats/captions.md), [archives](docs/reference/formats/archives.md), [fonts](docs/reference/formats/fonts.md), [3D models](docs/reference/formats/models.md) and [decks](docs/reference/formats/presentations.md). What Iqleb does not read or write, and why: [unsupported and beta](docs/reference/formats/unsupported-and-beta.md).
