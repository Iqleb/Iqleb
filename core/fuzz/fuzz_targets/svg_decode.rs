#![no_main]

use libfuzzer_sys::fuzz_target;

const CONVERSION_STACK_BYTES: usize = 64 << 20;

fuzz_target!(init: iqleb_core::fuzz::install_panic_hook(), |data: &[u8]| {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(CONVERSION_STACK_BYTES)
            .spawn_scoped(scope, || iqleb_core::fuzz::svg_decode(data))
            .expect("the conversion thread starts")
            .join()
            .expect("the conversion thread returns")
    });
});
