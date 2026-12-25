//! With the feature `forms-code`: the forms library as the JIT's machine code, for the program to carry
//! (runtime/forms_code.rs). A build for another system than this one's has none and compiles when a form opens.

fn main() {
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
    use calcforms_calcvba_adapter::office;
    use calcvba_symbol::manifest as m;
    // The code does not depend on the project that uses the library.
    let user = m::SymbolProjectManifest {
        project_name: "FormsCode".into(),
        project_kind: m::ProjectKind::Library,
        modules: vec![m::ModuleUnit {
            module_name: "Unused".into(),
            module_kind: m::ModuleKind::Procedural,
            attributes: m::ModuleAttributes::named("Unused"),
            source: "Public Sub Unused1()\nEnd Sub\n".into(),
        }],
        references: vec![office::library_reference()],
        reference_projects: vec![office::library_declarations()],
        conditional_constants: Default::default(),
        conditional_compilation_target: Default::default(),
        codepage: None,
    };
    let code = calcvba_host::Module::load_project_with_compiled_references(
        &user,
        &[office::library_image()],
        &calcvba_symbol::CatalogTypeLibResolver,
        calcvba_host::portability::Mode::WindowsFaithful,
    )
    .and_then(|module| module.stored_code("MSForms", &|_| true))
    .unwrap_or_else(|error| panic!("the forms library does not compile to machine code: {error}"));
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("forms.code"), code).expect("write the forms library's code");
}
