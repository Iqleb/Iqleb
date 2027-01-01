#[path = "archive_contract/mod.rs"]
mod archive_contract;
#[path = "archive_formats/mod.rs"]
mod archive_formats;
#[path = "atomic_output/mod.rs"]
mod atomic_output;
#[path = "binary_json/mod.rs"]
mod binary_json;
#[path = "cab_archive/mod.rs"]
mod cab_archive;
#[path = "cancellation.rs"]
mod cancellation;
#[path = "claim_recreate.rs"]
mod claim_recreate;
#[path = "codec_archive/mod.rs"]
mod codec_archive;
#[path = "common/mod.rs"]
mod common;
#[path = "compressed_damage_wording.rs"]
mod compressed_damage_wording;
#[path = "compressed_early_refusal.rs"]
mod compressed_early_refusal;
#[path = "compressed_inputs/mod.rs"]
mod compressed_inputs;
#[path = "compressed_truncation.rs"]
mod compressed_truncation;
#[path = "cut_files/mod.rs"]
mod cut_files;
#[path = "edge_cases_bson.rs"]
mod edge_cases_bson;
#[path = "edge_cases_cbor.rs"]
mod edge_cases_cbor;
#[path = "edge_cases_cbz.rs"]
mod edge_cases_cbz;
#[path = "edge_cases_msgpack.rs"]
mod edge_cases_msgpack;
#[path = "edge_cases_tar.rs"]
mod edge_cases_tar;
#[path = "edge_cases_targz.rs"]
mod edge_cases_targz;
#[path = "edge_cases_zip.rs"]
mod edge_cases_zip;
#[path = "gzip_archive/mod.rs"]
mod gzip_archive;
#[path = "iso_archive/mod.rs"]
mod iso_archive;
#[path = "shared_input_cap.rs"]
mod shared_input_cap;
#[path = "single_pass.rs"]
mod single_pass;
#[path = "staging_long_output_path.rs"]
mod staging_long_output_path;
#[path = "staging_mode.rs"]
mod staging_mode;
#[path = "streaming_output.rs"]
mod streaming_output;
#[path = "teardown.rs"]
mod teardown;
#[path = "truncated_avro_orc.rs"]
mod truncated_avro_orc;
#[path = "windows_path_edges/mod.rs"]
mod windows_path_edges;
#[path = "xz_parity.rs"]
mod xz_parity;
#[path = "zip_declared_size.rs"]
mod zip_declared_size;
#[path = "zip_declared_size_boundary.rs"]
mod zip_declared_size_boundary;
#[path = "zip_member_checksums.rs"]
mod zip_member_checksums;
