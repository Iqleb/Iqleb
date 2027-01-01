use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::{Compression, InputFormat, OutputFormat};

pub fn default_output_format(input: InputFormat) -> OutputFormat {
    match input {
        InputFormat::Parquet => OutputFormat::Csv,
        InputFormat::Pdf
        | InputFormat::Markdown
        | InputFormat::Html
        | InputFormat::PlainText
        | InputFormat::Asciidoc
        | InputFormat::Rst
        | InputFormat::Epub
        | InputFormat::Fb2
        | InputFormat::Odt
        | InputFormat::Rtf
        | InputFormat::Rtfd
        | InputFormat::TextClipping => OutputFormat::Docx,
        InputFormat::Docx | InputFormat::Eml | InputFormat::Mbox | InputFormat::Ipynb => {
            OutputFormat::Markdown
        }
        InputFormat::Png
        | InputFormat::Jpeg
        | InputFormat::Bmp
        | InputFormat::Tiff
        | InputFormat::Webp
        | InputFormat::Gif
        | InputFormat::Tga
        | InputFormat::Pnm
        | InputFormat::Qoi
        | InputFormat::Ico
        | InputFormat::Icns
        | InputFormat::Svg
        | InputFormat::Psd
        | InputFormat::Raw => OutputFormat::Png,
        InputFormat::Wav
        | InputFormat::Aiff
        | InputFormat::M4a
        | InputFormat::Caf
        | InputFormat::Au => OutputFormat::Flac,
        InputFormat::Flac | InputFormat::Mp3 | InputFormat::OggVorbis => OutputFormat::Wav,
        InputFormat::Srt => OutputFormat::Vtt,
        InputFormat::Vtt
        | InputFormat::Ass
        | InputFormat::Ssa
        | InputFormat::Ttml
        | InputFormat::Sbv
        | InputFormat::MicroDvd
        | InputFormat::Lrc => OutputFormat::Srt,
        InputFormat::Zip => OutputFormat::TarGz,
        InputFormat::Tar
        | InputFormat::TarGz
        | InputFormat::TarZst
        | InputFormat::TarXz
        | InputFormat::TarBz2
        | InputFormat::Gzip
        | InputFormat::Zstd
        | InputFormat::Xz
        | InputFormat::Bzip2
        | InputFormat::Lz4
        | InputFormat::Cab
        | InputFormat::Iso
        | InputFormat::SevenZ => OutputFormat::Zip,
        InputFormat::Cbz | InputFormat::Cb7 => OutputFormat::Pdf,
        InputFormat::Mp4 | InputFormat::Mov | InputFormat::Webm | InputFormat::M4v => {
            OutputFormat::Mkv
        }
        InputFormat::Mkv
        | InputFormat::ThreeGp
        | InputFormat::ThreeG2
        | InputFormat::Mpegts
        | InputFormat::Mpegps => OutputFormat::Mp4,
        InputFormat::Ttf | InputFormat::Otf => OutputFormat::Woff2,
        InputFormat::Woff | InputFormat::Woff2 | InputFormat::Eot | InputFormat::Ttc => {
            OutputFormat::Ttf
        }
        InputFormat::Otc => OutputFormat::Otf,
        InputFormat::Stl | InputFormat::Ply => OutputFormat::Obj,
        InputFormat::Obj => OutputFormat::Ply,
        _ => OutputFormat::Parquet,
    }
}

pub fn default_output_path(input: &Path, to: OutputFormat) -> PathBuf {
    let base = without_wrapper_suffix(input);
    let extension = output_extension(&base, to);
    if base.file_stem().is_some_and(|stem| stem == ".") {
        return base.with_file_name(format!("..{extension}"));
    }
    base.with_extension(extension)
}

fn output_extension(input: &Path, to: OutputFormat) -> &'static str {
    match to {
        OutputFormat::Pnm if InputFormat::from_path(input).is_ok_and(is_image_input) => {
            iqleb_image::pnm_output_extension(input)
        }
        _ => to.extension(),
    }
}

fn is_image_input(format: InputFormat) -> bool {
    default_output_format(format) == OutputFormat::Png
}

pub fn sheet_output_path(input: &Path, sheet: &str, to: OutputFormat) -> PathBuf {
    let base = without_wrapper_suffix(input);
    let mut file = base
        .file_stem()
        .map_or_else(|| OsString::from("output"), OsStr::to_os_string);
    file.push(format!(
        "-{}.{}",
        sanitize_sheet_name(sheet),
        to.extension()
    ));
    input.with_file_name(file)
}

pub fn mirrored_output_dir(
    resolved_input: &Path,
    root: &Path,
    output_dir: &Path,
) -> Option<PathBuf> {
    let relative = resolved_input.strip_prefix(root).ok()?;
    Some(output_dir.join(relative.parent().unwrap_or(Path::new(""))))
}

fn without_wrapper_suffix(input: &Path) -> PathBuf {
    match input.file_stem() {
        Some(stem) if Compression::from_path(input).is_compressed() || is_zipped_book(input) => {
            input.with_file_name(stem)
        }
        _ => input.to_path_buf(),
    }
}

fn is_zipped_book(input: &Path) -> bool {
    input
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        && InputFormat::from_path(input) == Ok(InputFormat::Fb2)
}

pub(crate) fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
    )
}

fn sanitize_sheet_name(name: &str) -> String {
    let mapped: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() || is_bidi_control(c) => '_',
            c => c,
        })
        .collect();
    let trimmed = mapped.trim();
    if trimmed.is_empty() {
        "sheet".to_string()
    } else {
        trimmed.to_string()
    }
}
