//! Compiles the project behind DNA Calc's own forms, with the libraries it uses, so that a page
//! only has to read it.

use calcforms_calcvba_adapter::{extra, office, refedit};
use calcvba_host::{Module, portability::Mode};
use calcvba_symbol::manifest as m;
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vba");
    let unit = |name: &str, module_kind, file: &str| m::ModuleUnit {
        module_name: name.into(),
        module_kind,
        attributes: m::ModuleAttributes::named(name),
        source: fs::read_to_string(Path::new("vba").join(file)).expect("read the forms' code"),
    };
    let project = m::SymbolProjectManifest {
        project_name: "DnaForms".into(),
        project_kind: m::ProjectKind::Library,
        modules: vec![
            unit("Watch", m::ModuleKind::Class, "Watch.cls"),
            unit("Host", m::ModuleKind::Procedural, "Host.bas"),
        ],
        references: vec![office::library_reference(), extra::reference(), refedit::reference()],
        reference_projects: vec![office::library_declarations(), extra::declarations(), refedit::declarations()],
        conditional_constants: Default::default(),
        conditional_compilation_target: Default::default(),
        codepage: None,
    };
    let image = Module::load_project_with_compiled_references(
        &project,
        &[office::library_image(), extra::image(), refedit::image()],
        &calcvba_symbol::CatalogTypeLibResolver,
        Mode::WindowsFaithful,
    )
    .and_then(|module| module.to_image())
    .unwrap_or_else(|error| panic!("DNA Calc's forms do not compile: {error}"));
    let out = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    fs::write(Path::new(&out).join("forms.image"), image).expect("write the compiled forms");
}
