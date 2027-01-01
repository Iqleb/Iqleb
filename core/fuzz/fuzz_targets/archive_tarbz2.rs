#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: {
    iqleb_core::fuzz::install_panic_hook();
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "256");
}, |data: &[u8]| {
    let _ = iqleb_core::fuzz::archive_tarbz2(data);
});
