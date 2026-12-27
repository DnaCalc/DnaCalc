//! Compile the same library image on the system whose code the application will run.
pub fn stored_code(keep: &dyn Fn(&str) -> bool) -> Vec<u8> {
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
    calcvba_host::Module::load_project_with_compiled_references(
        &user,
        &[office::library_image()],
        &calcvba_symbol::CatalogTypeLibResolver,
        calcvba_host::portability::Mode::WindowsFaithful,
    )
    .and_then(|module| module.stored_code("MSForms", keep))
    .unwrap_or_else(|error| panic!("the forms library does not compile to machine code: {error}"))
}
