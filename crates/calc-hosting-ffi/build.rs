//! Keeps the C library in memory once a Linux program has loaded it. Rust's standard library leaves the address of its
//! clean-up code with each thread; a program that unloads the library (`dlclose`, VBA's `Declare`) and then ends such a
//! thread would jump to where the library was. `cargo xtask libraries` tries this with `unload.c`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,nodelete");
    }
}
