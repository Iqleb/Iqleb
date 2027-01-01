//! Conversion format and option types.

mod codec;
mod csv_options;
mod delimited_output;
mod fixed_widths;
mod output;
pub(crate) use output::is_bidi_control;
mod sheet;

pub use codec::{Codec, DEFAULT_ZSTD_LEVEL, MAX_ZSTD_LEVEL, MIN_ZSTD_LEVEL};
pub use csv_options::{parse_delimiter, CodePage, ColumnType, CsvOptions, InputEncoding};
pub use delimited_output::{
    parse_output_delimiter, validate_output_delimiter, DelimitedOutputOptions, LineEnding,
};
pub use fixed_widths::{FixedWidths, FixedWidthsError, MAX_FIXED_COLUMNS, MAX_FIXED_LINE_CHARS};
pub use output::{
    default_output_format, default_output_path, mirrored_output_dir, sheet_output_path,
};
pub use sheet::{Sheet, SheetKind, SheetSelector};

pub use iqleb_formats::{
    addon_format, addon_input, addon_route, allowed_outputs, route_maturity, routes, AddonFormat,
    AddonRoute, AddonValidator, Compression, Family, FamilyAvailability, InputFormat, Maturity,
    MissingAddon, OutputFormat, UnsupportedCompressedInput, UnsupportedInput,
    UnsupportedInputFormat, ADDON_FORMATS, ADDON_ROUTES, COMPOUND_INPUT_EXTENSIONS,
    COMPRESSION_EXTENSIONS, DECOMPRESSED_INPUT_EXTENSIONS, FAMILY_AVAILABILITY, INPUT_EXTENSIONS,
};

#[cfg(test)]
mod tests;
