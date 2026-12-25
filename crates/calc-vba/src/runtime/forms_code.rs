//! The forms library as machine code, made when the program was built (build.rs, feature `forms-code`), so that the
//! first form of a session does not wait for the JIT to compile the library.
use calcvba_host::{Error, Module};
use std::sync::{Arc, OnceLock};

static CODE: OnceLock<Arc<[u8]>> = OnceLock::new();
/// Why this processor or build can't run the code. Known after the first form's project.
static UNUSABLE: OnceLock<String> = OnceLock::new();

/// The project `compile` gives, with the library's code. A processor older than the code was made for (x86-64-v2)
/// compiles the library as it goes, which gives the same results later.
pub(super) fn attach(compile: impl Fn() -> Result<Module, Error>) -> Result<Module, Error> {
    let module = compile()?;
    if UNUSABLE.get().is_some() {
        return Ok(module);
    }
    let code = CODE.get_or_init(|| include_bytes!(concat!(env!("OUT_DIR"), "/forms.code")).as_slice().into());
    match module.with_stored_code(code.clone()) {
        Ok(module) => Ok(module),
        Err(why) => {
            let why = UNUSABLE.get_or_init(|| why.to_string());
            eprintln!("Forms open later in this session: the stored code of the forms library can't be used ({why}).");
            compile()
        }
    }
}

#[cfg(test)]
#[test]
fn the_stored_code_fits_this_build() {
    let library = calcforms_calcvba_adapter::office::library_image();
    let user = calcvba_symbol::manifest::SymbolProjectManifest {
        project_name: "Test".into(),
        project_kind: calcvba_symbol::manifest::ProjectKind::Library,
        modules: Vec::new(),
        references: vec![calcforms_calcvba_adapter::office::library_reference()],
        reference_projects: vec![calcforms_calcvba_adapter::office::library_declarations()],
        conditional_constants: Default::default(),
        conditional_compilation_target: Default::default(),
        codepage: None,
    };
    attach(|| {
        Module::load_project_with_compiled_references(
            &user,
            &[library],
            &calcvba_symbol::CatalogTypeLibResolver,
            calcvba_host::portability::Mode::WindowsFaithful,
        )
    })
    .unwrap();
    assert_eq!(UNUSABLE.get(), None);
}
