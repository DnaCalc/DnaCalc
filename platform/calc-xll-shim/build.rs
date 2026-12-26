fn main() {
    println!("cargo:rerun-if-changed=src/variadic.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        cc::Build::new()
            .file("src/variadic.c")
            .warnings(true)
            .compile("xlcall_variadic");
        // Pull the C variadic exports into the cdylib; stable Rust cannot define C varargs.
        // The SDK XLCALL32.LIB imports these by number, not by name.
        println!("cargo:rustc-cdylib-link-arg=/EXPORT:Excel12");
        for (export, ordinal) in [("XLCallVer", 1), ("Excel4", 2), ("Excel4v", 3), ("LPenHelper", 4)] {
            println!("cargo:rustc-cdylib-link-arg=/EXPORT:{export},@{ordinal}");
        }
        for symbol in ["Excel12", "Excel4", "Excel4v"] {
            println!("cargo:rustc-cdylib-link-arg=/INCLUDE:{symbol}");
        }
    }
}
