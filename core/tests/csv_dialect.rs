//! CSV/TSV/TXT dialect override tests.

#[path = "csv_dialect/blank_headers.rs"]
mod blank_headers;
#[path = "csv_dialect/delimiter_suggestion.rs"]
mod delimiter_suggestion;
#[path = "csv_dialect/encoding_guess.rs"]
mod encoding_guess;
#[path = "csv_dialect/explicit_options.rs"]
mod explicit_options;
#[path = "csv_dialect/final_comment_lines.rs"]
mod final_comment_lines;
#[path = "csv_dialect/sep_line.rs"]
mod sep_line;
