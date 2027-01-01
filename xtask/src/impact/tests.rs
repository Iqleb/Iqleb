use super::*;

mod followed_names;
mod function_changes;
mod imports_and_modules;
mod item_parsing;
mod lexer;
mod macro_calls;
mod manifests;
mod map_format;
mod method_pairs;
mod numbering;
mod reads;
mod recorded_repository;
#[cfg(target_os = "linux")]
mod recording;
mod running;
mod selection;
mod source_reading;
mod store;
mod support;
mod type_and_trait_changes;
mod unrecorded_programs;
mod value_changes;
mod visibility;
mod whole_repository;
