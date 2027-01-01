const _: Option<&str> = option_env!("IQLEB_CHECKOUT");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("TARGET").as_deref() == Ok("x86_64-unknown-linux-gnu") {
        println!("cargo:rustc-link-arg-bin=iqleb=-Wl,--wrap=pidfd_spawnp,--wrap=pidfd_getpid");
    }
}
