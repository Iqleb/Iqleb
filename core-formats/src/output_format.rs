use crate::family::Family;
use std::fmt;

macro_rules! first {
    ($first:literal $(, $rest:literal)*) => {
        $first
    };
}

macro_rules! output_formats {
    ($(
        $family:ident {
            $(
                $format:ident => $extension:literal $(as $token:literal)?,
                $menu_label:literal, [$($alias:literal),*];
            )*
        }
    )*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize))]
        #[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
        pub enum OutputFormat {
            $($($format,)*)*
        }

        impl OutputFormat {
            pub const ALL: [OutputFormat; [$($(OutputFormat::$format,)*)*].len()] =
                [$($(OutputFormat::$format,)*)*];

            pub const fn family(self) -> Family {
                match self {
                    $($(OutputFormat::$format => Family::$family,)*)*
                }
            }

            pub const fn offered_in_menus(self) -> bool {
                !matches!(self, OutputFormat::MicroDvd)
            }

            pub fn extension(self) -> &'static str {
                match self {
                    $($(OutputFormat::$format => $extension,)*)*
                }
            }

            pub fn token(self) -> &'static str {
                match self {
                    $($(OutputFormat::$format => first!($($token,)? $extension),)*)*
                }
            }

            pub fn from_extension(value: &str) -> Option<Self> {
                Self::from_lowercase_extension(&value.to_ascii_lowercase())
            }

            fn from_lowercase_extension(value: &str) -> Option<Self> {
                match value {
                    $($($($alias => Some(OutputFormat::$format),)*)*)*
                    _ => None,
                }
            }

            pub fn from_token(value: &str) -> Option<Self> {
                match value.to_ascii_lowercase().as_str() {
                    $($($($token => Some(OutputFormat::$format),)?)*)*
                    other => Self::from_lowercase_extension(other),
                }
            }

            pub const fn is_geodata(self) -> bool {
                matches!(
                    self,
                    OutputFormat::Geojson | OutputFormat::Gpx | OutputFormat::Kml | OutputFormat::Kmz
                )
            }

            pub fn menu_label(self) -> &'static str {
                match self {
                    $($(OutputFormat::$format => $menu_label,)*)*
                }
            }
        }
    };
}

output_formats! {
    Tabular {
        Parquet => "parquet", "to Parquet", ["parquet"];
        Arrow => "arrow", "to Arrow IPC", ["arrow", "feather"];
        Csv => "csv", "to CSV", ["csv"];
        Tsv => "tsv", "to TSV", ["tsv"];
        Psv => "psv", "to PSV", ["psv"];
        DelimitedText => "txt" as "delimited-text", "to delimited text", [];
        Json => "json", "to JSON", ["json"];
        Jsonl => "jsonl", "to JSONL", ["jsonl", "ndjson"];
        Msgpack => "msgpack", "to MessagePack", ["msgpack", "mpk"];
        Bson => "bson", "to BSON", ["bson"];
        Cbor => "cbor", "to CBOR", ["cbor"];
        Xlsx => "xlsx", "to Excel", ["xlsx", "xlsm"];
        Ods => "ods", "to OpenDocument (ODS)", ["ods"];
        Geojson => "geojson", "to GeoJSON", ["geojson"];
        Gpx => "gpx", "to GPX", ["gpx"];
        Kml => "kml", "to KML", ["kml"];
        Kmz => "kmz", "to KMZ", ["kmz"];
    }
    Document {
        Docx => "docx", "to Word (DOCX)", ["docx"];
        Markdown => "md" as "markdown", "to Markdown", ["md", "markdown"];
        PlainText => "txt" as "plain-text", "to plain text", [];
    }
    Image {
        Png => "png", "to PNG", ["png"];
        Jpeg => "jpg", "to JPEG", ["jpg", "jpeg", "jfif"];
        Bmp => "bmp", "to BMP", ["bmp"];
        Tiff => "tiff", "to TIFF", ["tif", "tiff"];
        Webp => "webp", "to WebP", ["webp"];
        Gif => "gif", "to GIF", ["gif"];
        Tga => "tga", "to TGA", ["tga"];
        Pnm => "pnm", "to PNM", ["pgm", "ppm", "pnm", "pam"];
        Qoi => "qoi", "to QOI", ["qoi"];
        Ico => "ico", "to ICO", ["ico"];
        Icns => "icns", "to ICNS", ["icns"];
    }
    Document {
        Pdf => "pdf", "to PDF", ["pdf"];
        Html => "html", "to HTML", ["html"];
        Epub => "epub", "to EPUB", ["epub"];
        Odt => "odt", "to ODT", ["odt"];
    }
    Audio {
        Wav => "wav", "to WAV", ["wav", "wave"];
        Aiff => "aiff", "to AIFF", ["aiff", "aif"];
        Flac => "flac", "to FLAC", ["flac"];
        M4a => "m4a", "to M4A", ["m4a"];
        Caf => "caf", "to CAF", ["caf"];
        Au => "au", "to AU", ["au"];
    }
    Video {
        Mp4 => "mp4", "to MP4", ["mp4"];
        Mov => "mov", "to MOV", ["mov"];
        Mkv => "mkv", "to MKV", ["mkv"];
        Webm => "webm", "to WebM", ["webm"];
        ThreeGp => "3gp", "to 3GP", ["3gp"];
        ThreeG2 => "3g2", "to 3G2", ["3g2"];
        M4v => "m4v", "to M4V", ["m4v"];
    }
    Subtitle {
        Srt => "srt", "to SRT", ["srt"];
        Vtt => "vtt", "to WebVTT", ["vtt"];
        Ass => "ass", "to ASS", ["ass"];
        Ssa => "ssa", "to SSA", ["ssa"];
        Lrc => "lrc", "to LRC", ["lrc"];
        Ttml => "ttml", "to TTML", ["ttml", "dfxp"];
        Sbv => "sbv", "to SBV", ["sbv"];
        MicroDvd => "sub" as "microdvd", "to MicroDVD", ["sub"];
    }
    Archive {
        Zip => "zip", "to ZIP", ["zip"];
        Tar => "tar", "to TAR", ["tar"];
        TarGz => "tar.gz", "to TAR.GZ", ["tgz", "tar.gz"];
        TarZst => "tar.zst", "to TAR.ZST", ["tzst", "tar.zst"];
        TarXz => "tar.xz", "to TAR.XZ", ["txz", "tar.xz"];
        TarBz2 => "tar.bz2", "to TAR.BZ2", ["tbz2", "tar.bz2"];
        Gz => "gz" as "gz", "to GZIP", [];
        Zst => "zst" as "zst", "to Zstandard", [];
        Xz => "xz" as "xz", "to XZ", [];
        Bz2 => "bz2" as "bz2", "to BZIP2", [];
        Lz4 => "lz4" as "lz4", "to LZ4", [];
        SevenZ => "7z", "to 7Z", ["7z"];
    }
    Font {
        Ttf => "ttf", "to TrueType", ["ttf"];
        Otf => "otf", "to OpenType", ["otf"];
        Woff => "woff", "to WOFF", ["woff"];
        Woff2 => "woff2", "to WOFF2", ["woff2"];
    }
    Model {
        Stl => "stl", "to STL", ["stl"];
        Obj => "obj", "to OBJ", ["obj"];
        Ply => "ply", "to PLY", ["ply"];
    }
    Presentation {
        Pptx => "pptx", "to PowerPoint (PPTX)", ["pptx"];
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.token().to_uppercase().as_str())
    }
}
