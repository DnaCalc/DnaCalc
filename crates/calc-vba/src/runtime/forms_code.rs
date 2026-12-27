//! Stored library code from the native executable or the page's own bundle.
use calcvba_host::{Error, Module};
use std::sync::{Arc, OnceLock};

static CODE: OnceLock<Result<Arc<[u8]>, String>> = OnceLock::new();
static UNUSABLE: OnceLock<String> = OnceLock::new();

#[cfg(target_arch = "wasm32")]
struct Source {
    fetch: fn() -> Result<Vec<u8>, String>,
    warn: fn(&str),
}
#[cfg(target_arch = "wasm32")]
static SOURCE: OnceLock<Source> = OnceLock::new();

/// Install the worker's loader for trusted code shipped with the application.
/// Never supply code from the workbook or an add-in.
#[cfg(target_arch = "wasm32")]
pub fn set_forms_code_source(fetch: fn() -> Result<Vec<u8>, String>, warn: fn(&str)) {
    let _ = SOURCE.set(Source { fetch, warn });
}

/// Once a file fails to load or match, leave this and later projects on the ordinary JIT.
pub(super) fn attach(compile: impl Fn() -> Result<Module, Error>) -> Result<Module, Error> {
    let module = compile()?;
    if UNUSABLE.get().is_some() {
        return Ok(module);
    }
    #[cfg(forms_code)]
    let (fetch, warn) = (
        || {
            Ok(include_bytes!(concat!(env!("OUT_DIR"), "/forms.code"))
                .as_slice()
                .into())
        },
        |line: &str| eprintln!("{line}"),
    );
    #[cfg(target_arch = "wasm32")]
    let (fetch, warn) = match SOURCE.get() {
        Some(source) => (|| (source.fetch)().map(Arc::from), source.warn),
        None => return Ok(module),
    };
    let refuse = |why: String| {
        UNUSABLE.get_or_init(|| {
            warn(&format!("Forms open later in this session: the stored code of the forms library can't be used ({why})."));
            why
        });
    };
    match CODE.get_or_init(fetch) {
        Err(why) => {
            refuse(why.clone());
            Ok(module)
        }
        Ok(code) => match module.with_stored_code(code.clone()) {
            Ok(module) => Ok(module),
            Err(why) => {
                refuse(why.to_string());
                compile()
            }
        },
    }
}

#[cfg(all(test, forms_code))]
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
