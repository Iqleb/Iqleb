#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: iqleb_core::fuzz::install_panic_hook(), |data: &[u8]| {
    let _ = iqleb_core::fuzz::read_parquet(data);
});

libfuzzer_sys::fuzz_mutator!(|data: &mut [u8], size: usize, max_size: usize, seed: u32| {
    if iqleb_core::footer_mutator::is_footer_shaped(data, size) {
        let new_size = iqleb_core::footer_mutator::mutate_metadata_region(seed, data, size);
        return new_size.min(max_size);
    }
    libfuzzer_sys::fuzzer_mutate(data, size, max_size)
});
