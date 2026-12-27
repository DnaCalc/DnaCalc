//! With the feature `forms-code`: the forms library as the JIT's machine code, for the program to carry
//! (runtime/forms_code.rs). A build for another system than this one's has none and compiles when a form opens.

#[cfg(feature = "forms-code")]
mod forms_writer;

fn main() {
    println!("cargo:rerun-if-changed=forms_writer.rs");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(forms_code)");
    #[cfg(feature = "forms-code")]
    if std::env::var("TARGET") == std::env::var("HOST") && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
    {
        write();
        println!("cargo:rustc-cfg=forms_code");
    }
}

#[cfg(feature = "forms-code")]
fn write() {
    let code = forms_writer::stored_code(&|_| true);
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("forms.code"), code).expect("write the forms library's code");
}
