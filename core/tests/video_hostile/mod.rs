mod support;

mod bmff_metadata;
mod bmff_tables;
mod bounded_work;
mod brand_and_stream_families;
mod budget;
mod cancellation;
mod channel_counts;
mod codec_config;
mod damaged_files;
mod declared_sizes;
mod differential;
#[cfg(target_os = "linux")]
mod disk_full;
mod large_files;
mod long_recordings;
mod matroska_blocks;
#[cfg(target_os = "linux")]
mod memory_bombs;
mod nesting;
mod output_bounds;
mod read_bounds;
mod seeds;
mod timestamps;
