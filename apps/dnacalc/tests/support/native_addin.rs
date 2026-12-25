use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

#[allow(dead_code)]
pub fn build() -> PathBuf {
    build_from("portable_addin")
}

/// The shared library of `<name>.c` in calc-xll-host's fixtures, in a folder of its own.
pub fn build_from(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let directory =
        std::env::temp_dir().join(format!("dnacalc-native-addin-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let library = directory.join(format!("{name}.xll"));
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let include = source.join("calc-xll-abi/include");
    let output = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-shared",
            "-fPIC",
            "-fshort-wchar",
            "-I",
        ])
        .arg(&include)
        .arg(source.join("calc-xll-host/tests/fixtures").join(format!("{name}.c")))
        .arg(include.join("xlcall.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .expect("a C compiler is required to build the fixture");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    library
}
