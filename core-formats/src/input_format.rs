use crate::family::{family_closed, Family};
use crate::input_files::{
    format_extension, Compression, UnsupportedCompressedInput, UnsupportedInput,
    UnsupportedInputFormat,
};
use crate::matrix::*;
use crate::MissingAddon;
use std::fmt;
use std::path::Path;

macro_rules! has_flag {
    ($wanted:ident) => {
        false
    };
    (input_only input_only $($rest:ident)*) => {
        true
    };
    (compressed compressed $($rest:ident)*) => {
        true
    };
    ($wanted:ident $other:ident $($rest:ident)*) => {
        has_flag!($wanted $($rest)*)
    };
}

macro_rules! input_formats {
    ($(
        $family:ident {
            $(
                $format:ident => $label:literal,
                [$($extension:literal),*] $(+ [$($unlisted:literal),*])?,
                $row:path $(, $flag:ident)* ;
            )*
        }
    )*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize))]
        #[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
        #[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
        #[cfg_attr(feature = "ts-export", ts(rename_all = "lowercase"))]
        pub enum InputFormat {
            $($($format,)*)*
        }

        pub const INPUT_EXTENSIONS: &[&str] = &[$($($($extension,)*)*)*];

        pub const UNLISTED_INPUT_EXTENSIONS: &[&str] = &[$($($($($unlisted,)*)?)*)*];

        const _: () = {
            $($(family_closed(&[InputFormat::$format], $row.outputs);)*)*
        };

        impl InputFormat {
            pub const ALL: [InputFormat; [$($(InputFormat::$format,)*)*].len()] =
                [$($(InputFormat::$format,)*)*];

            pub fn from_extension(ext: &str) -> Option<Self> {
                match ext.to_ascii_lowercase().as_str() {
                    $($(
                        $($extension => Some(InputFormat::$format),)*
                        $($($unlisted => Some(InputFormat::$format),)*)?
                    )*)*
                    _ => None,
                }
            }

            pub const fn is_input_only(self) -> bool {
                match self {
                    $($(InputFormat::$format => has_flag!(input_only $($flag)*),)*)*
                }
            }

            pub const fn reads_compressed(self) -> bool {
                match self {
                    $($(InputFormat::$format => has_flag!(compressed $($flag)*),)*)*
                }
            }

            pub const fn family(self) -> Family {
                match self {
                    $($(InputFormat::$format => Family::$family,)*)*
                }
            }

            pub fn label(self) -> &'static str {
                match self {
                    $($(InputFormat::$format => $label,)*)*
                }
            }

            pub(crate) fn matrix_row(self) -> &'static Row {
                match self {
                    $($(InputFormat::$format => &$row,)*)*
                }
            }
        }
    };
}

pub const COMPOUND_INPUT_EXTENSIONS: &[&str] = &["fb2.zip"];

pub const CHOSEN_INPUT_FORMATS: &[InputFormat] = &[InputFormat::PlainText, InputFormat::HtmlTables];

pub const SHELL_EXCLUDED_EXTENSIONS: &[&str] = &["ts"];

pub fn shell_input_extensions() -> impl Iterator<Item = &'static str> {
    INPUT_EXTENSIONS
        .iter()
        .copied()
        .filter(|ext| !SHELL_EXCLUDED_EXTENSIONS.contains(ext))
}

input_formats! {
    Tabular {
        Csv => "CSV", ["csv"], CSV_ROW, compressed;
        Tsv => "TSV", ["tsv"], TSV_ROW, compressed;
        Psv => "PSV", ["psv"], PSV_ROW, compressed;
        Txt => "delimited text", ["txt"], TXT_ROW, compressed;
    }
    Document {
        PlainText => "plain text document", [], PLAIN_TEXT_ROW, compressed;
    }
    Tabular {
        Json => "JSON", ["json"], JSON_ROW, compressed;
        Jsonl => "JSONL", ["jsonl", "ndjson"], JSONL_ROW, compressed;
        Msgpack => "MessagePack", ["msgpack", "mpk"], MSGPACK_ROW;
        Bson => "BSON", ["bson"], BSON_ROW;
        Cbor => "CBOR", ["cbor"], CBOR_ROW;
        Xlsx => "Excel (xlsx)", ["xlsx", "xlsm", "xltx", "xltm", "xlam"], XLSX_ROW;
        Xls => "Excel (xls)", ["xls"], XLS_ROW, input_only;
        Xlsb => "Excel (xlsb)", ["xlsb"], XLS_ROW, input_only;
        Ods => "OpenDocument Spreadsheet", ["ods"], ODS_ROW;
    }
    Document {
        Pdf => "PDF document", ["pdf"], PDF_ROW;
        Docx => "DOCX document", ["docx"], DOCX_ROW;
        Markdown => "Markdown document", ["md", "markdown"], MARKDOWN_ROW;
        Rtf => "RTF document", ["rtf"], RTF_ROW, input_only;
        Rtfd => "RTFD document bundle", ["rtfd"], APPLE_TEXT_ROW, input_only;
        TextClipping => "macOS text clipping", ["textclipping"], APPLE_TEXT_ROW, input_only;
        Html => "HTML document", ["html", "htm"], HTML_ROW;
        Asciidoc => "AsciiDoc document", ["adoc", "asciidoc"], MARKUP_ROW, input_only;
        Rst => "reStructuredText document", ["rst"], MARKUP_ROW, input_only;
        Epub => "EPUB book", ["epub"], EPUB_ROW;
        Odt => "ODT document", ["odt"], ODT_ROW;
        Fb2 => "FictionBook book", ["fb2"] + ["fb2.zip"], FB2_ROW, input_only;
        Ipynb => "Jupyter notebook", ["ipynb"], NOTEBOOK_ROW, input_only;
        Eml => "EML mail message", ["eml"], MAIL_ROW, input_only;
        Mbox => "MBOX mailbox", ["mbox"], MAIL_ROW, input_only;
    }
    Tabular {
        Parquet => "Parquet", ["parquet"], PARQUET_ROW;
        Avro => "Avro", ["avro"], NO_TWIN_ROW, input_only;
        Orc => "ORC", ["orc"], NO_TWIN_ROW, input_only;
        Arrow => "Arrow IPC (Feather)", ["arrow", "feather"], ARROW_ROW;
        Sqlite => "SQLite", ["db", "sqlite", "sqlite3"], NO_TWIN_ROW, input_only;
        Vcard => "vCard", ["vcf", "vcard"], NO_TWIN_ROW, input_only;
        Icalendar => "iCalendar", ["ics", "ical", "icalendar"], NO_TWIN_ROW, input_only;
        Dbf => "dBase (DBF)", ["dbf"], NO_TWIN_ROW, input_only;
        Fwf => "fixed-width text", ["fwf"] + ["dat"], NO_TWIN_ROW, input_only;
        Stata => "Stata", ["dta"], NO_TWIN_ROW, input_only;
        Xpt => "SAS transport", ["xpt"], XPT_ROW, input_only;
        Xml => "XML records", ["xml"], NO_TWIN_ROW, input_only;
        HtmlTables => "HTML tables", [] + ["html-tables"], NO_TWIN_ROW, input_only;
        Geojson => "GeoJSON", ["geojson"], GEODATA_ROW;
        Gpx => "GPX", ["gpx"], GEODATA_ROW;
        Kml => "KML", ["kml"], GEODATA_ROW;
        Kmz => "KMZ", ["kmz"], GEODATA_ROW;
        Shapefile => "Esri Shapefile", ["shp"], GEODATA_ROW, input_only;
        Geopackage => "GeoPackage", ["gpkg"], GEODATA_ROW, input_only;
    }
    Image {
        Png => "PNG", ["png"], IMAGE_ROW;
        Jpeg => "JPEG", ["jpg", "jpeg", "jfif"], IMAGE_ROW;
        Bmp => "BMP", ["bmp"], IMAGE_ROW;
        Tiff => "TIFF", ["tif", "tiff"], IMAGE_ROW;
        Webp => "WebP", ["webp"], IMAGE_ROW;
        Gif => "GIF", ["gif"], IMAGE_ROW;
        Tga => "TGA", ["tga"], IMAGE_ROW;
        Pnm => "PNM", ["pbm", "pgm", "ppm", "pnm", "pam"], IMAGE_ROW;
        Qoi => "QOI", ["qoi"], IMAGE_ROW;
        Ico => "ICO", ["ico"], IMAGE_ROW;
        Icns => "ICNS", ["icns"], IMAGE_ROW;
    }
    Audio {
        Wav => "WAV", ["wav", "wave"], PCM_AUDIO_ROW;
        Aiff => "AIFF", ["aiff", "aif", "aifc"], PCM_AUDIO_ROW;
        Flac => "FLAC", ["flac"], FLAC_ROW;
        Mp3 => "MP3", ["mp3"], crate::audio::MP3_ROW, input_only;
        OggVorbis => "Ogg Vorbis", ["ogg", "oga"], crate::audio::OGG_VORBIS_ROW, input_only;
        M4a => "M4A", ["m4a"], crate::audio::M4A_ROW;
        Caf => "CAF", ["caf"], crate::audio::CAF_ROW;
        Au => "AU", ["au", "snd"], crate::audio::AU_ROW;
    }
    Image {
        Svg => "SVG", ["svg"], SVG_ROW, input_only;
        Psd => "PSD", ["psd", "psb"], PSD_ROW, input_only;
        Raw => "camera RAW", ["dng", "cr2", "cr3", "nef", "nrw", "pef", "srw"], RAW_ROW, input_only;
    }
    Video {
        Mp4 => "MP4", ["mp4"], crate::video::MP4_ROW;
        Mov => "MOV", ["mov"], crate::video::MOV_ROW;
        Mkv => "MKV", ["mkv"], crate::video::MKV_ROW;
        Webm => "WebM", ["webm"], crate::video::WEBM_ROW;
        ThreeGp => "3GP", ["3gp"], crate::video::THREE_GP_ROW;
        ThreeG2 => "3G2", ["3g2"], crate::video::THREE_G2_ROW;
        M4v => "M4V", ["m4v"], crate::video::M4V_ROW;
        Mpegts => "MPEG-TS", ["ts", "mts", "m2ts"], crate::video::MPEGTS_ROW, input_only;
        Mpegps => "MPEG-PS", ["mpg", "mpeg", "vob"], crate::video::MPEGPS_ROW, input_only;
    }
    Subtitle {
        Srt => "SRT", ["srt"], crate::subtitle::SRT_ROW;
        Vtt => "WebVTT", ["vtt"], crate::subtitle::VTT_ROW;
        Ass => "ASS", ["ass"], crate::subtitle::ASS_ROW;
        Ssa => "SSA", ["ssa"], crate::subtitle::SSA_ROW;
        Lrc => "LRC", ["lrc"], crate::subtitle::LRC_ROW;
        Ttml => "TTML", ["ttml", "dfxp"], crate::subtitle::TTML_ROW;
        Sbv => "SBV", ["sbv"], crate::subtitle::SBV_ROW;
        MicroDvd => "MicroDVD", ["sub"], crate::subtitle::MICRODVD_ROW;
    }
    Archive {
        Zip => "ZIP archive", ["zip"], crate::archive::ZIP_ROW;
        Tar => "TAR archive", ["tar"], crate::archive::TAR_ROW;
        TarGz => "TAR.GZ archive", ["tgz"] + ["tar.gz"], crate::archive::TAR_GZ_ROW;
        TarZst => "TAR.ZST archive", ["tzst"] + ["tar.zst"], crate::archive::TAR_ZST_ROW;
        TarXz => "TAR.XZ archive", ["txz"] + ["tar.xz"], crate::archive::TAR_XZ_ROW;
        TarBz2 => "TAR.BZ2 archive", ["tbz2"] + ["tar.bz2"], crate::archive::TAR_BZ2_ROW;
        Gzip => "GZIP file", [], crate::archive::GZIP_ROW, compressed;
        Zstd => "Zstandard file", [], crate::archive::ZSTD_ROW, compressed;
        Xz => "XZ file", [], crate::archive::XZ_ROW, compressed;
        Bzip2 => "BZIP2 file", [], crate::archive::BZIP2_ROW, compressed;
        Lz4 => "LZ4 file", ["lz4"], crate::archive::LZ4_ROW;
        Cab => "Windows cabinet", ["cab"], crate::archive::CAB_ROW, input_only;
        Iso => "ISO 9660 disc image", ["iso"], crate::archive::ISO_ROW, input_only;
        SevenZ => "7Z archive", ["7z"], crate::archive::SEVEN_Z_ROW;
        Cbz => "CBZ comic archive", ["cbz"], crate::archive::CBZ_ROW, input_only;
        Cb7 => "CB7 comic archive", ["cb7"], crate::archive::CB7_ROW, input_only;
    }
    Font {
        Ttf => "TrueType font", ["ttf"], crate::font::TTF_ROW;
        Otf => "OpenType font", ["otf"], crate::font::OTF_ROW;
        Woff => "WOFF font", ["woff"], crate::font::WOFF_ROW;
        Woff2 => "WOFF2 font", ["woff2"], crate::font::WOFF2_ROW;
        Eot => "Embedded OpenType font", ["eot"], crate::font::EOT_ROW, input_only;
        Ttc => "TrueType collection", ["ttc"], crate::font::TTC_ROW, input_only;
        Otc => "OpenType collection", ["otc"], crate::font::OTC_ROW, input_only;
    }
    Model {
        Stl => "STL model", ["stl"], crate::model::STL_ROW;
        Obj => "OBJ model", ["obj"], crate::model::OBJ_ROW;
        Ply => "PLY model", ["ply"], crate::model::PLY_ROW;
    }
    Presentation {
        Pptx => "PowerPoint presentation", ["pptx", "ppsx", "potx", "pptm", "ppsm", "potm"], crate::presentation::PPTX_ROW;
        Odp => "OpenDocument presentation", ["odp", "fodp"], crate::presentation::ODP_ROW, input_only;
    }
}

impl InputFormat {
    pub fn from_path(path: &Path) -> Result<Self, UnsupportedInput> {
        let compression = Compression::from_path(path);
        let format = format_extension(path)
            .as_deref()
            .and_then(Self::from_extension);
        match (format, compression) {
            (Some(InputFormat::Tar), Compression::Gzip) => Ok(InputFormat::TarGz),
            (Some(InputFormat::Tar), Compression::Zstd) => Ok(InputFormat::TarZst),
            (Some(InputFormat::Tar), Compression::Xz) => Ok(InputFormat::TarXz),
            (Some(InputFormat::Tar), Compression::Bzip2) => Ok(InputFormat::TarBz2),
            (Some(format), _) if !compression.is_compressed() || format.reads_compressed() => {
                Ok(format)
            }
            (None, Compression::Gzip) => Ok(InputFormat::Gzip),
            (None, Compression::Zstd) => Ok(InputFormat::Zstd),
            (None, Compression::Xz) => Ok(InputFormat::Xz),
            (None, Compression::Bzip2) => Ok(InputFormat::Bzip2),
            (Some(_), _) => Err(UnsupportedInput::Compression(UnsupportedCompressedInput {
                path: path.display().to_string(),
            })),
            (None, _) => Err(match MissingAddon::for_path(path) {
                Some(missing) => UnsupportedInput::Addon(missing),
                None => UnsupportedInput::Format(UnsupportedInputFormat {
                    path: path.display().to_string(),
                }),
            }),
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "html-tables" => Some(InputFormat::HtmlTables),
            "text-clipping" | "textclipping" => Some(InputFormat::TextClipping),
            other => Self::from_extension(other),
        }
    }

    pub const fn is_bundle_directory(self) -> bool {
        matches!(self, InputFormat::Rtfd)
    }

    pub fn is_workbook(self) -> bool {
        matches!(
            self,
            InputFormat::Xlsx | InputFormat::Xls | InputFormat::Xlsb | InputFormat::Ods
        )
    }

    pub fn has_sheets(self) -> bool {
        self.is_workbook()
            || matches!(
                self,
                InputFormat::Sqlite
                    | InputFormat::Icalendar
                    | InputFormat::Xpt
                    | InputFormat::Xml
                    | InputFormat::HtmlTables
                    | InputFormat::Gpx
                    | InputFormat::Geopackage
                    | InputFormat::Mbox
            )
    }
}

impl fmt::Display for InputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
