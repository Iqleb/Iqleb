#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: iqleb_core::fuzz::install_panic_hook(), |data: &[u8]| {
    let path = String::from_utf8_lossy(data);
    let _ = iqleb_core::fuzz::detect_format(&path);
});
