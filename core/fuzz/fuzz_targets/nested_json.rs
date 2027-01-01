#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: iqleb_core::fuzz::install_panic_hook(), |data: &[u8]| {
    let _ = iqleb_core::fuzz::infer_nested_json(data);
});
