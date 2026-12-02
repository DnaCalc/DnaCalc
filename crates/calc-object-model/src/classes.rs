//! The class table: the one place that turns a CLSID or a ProgID into an object
//! (docs/design/PORTABLE_EXECUTION.md 5.1). `CreateObject`, `New Lib.Class` and a native
//! caller's class factory all resolve through it, so the three agree on what exists.
//! Not here: the registry, apartments, marshalling, monikers, the ROT, DCOM.

use crate::descriptor::{Descriptor, Guid};
use crate::model::{AutoError, ObjectModel};
use crate::object::ObjectRef;
use std::collections::HashMap;
use std::rc::Rc;

/// Makes one instance of a class over the model that activated it.
pub type Factory = Rc<dyn Fn(&dyn ObjectModel) -> Result<ObjectRef, AutoError>>;

/// What the class table knows of one class.
#[derive(Clone)]
pub struct ClassEntry {
    /// The class identifier.
    pub clsid: Guid,
    /// The ProgIDs the class answers to (version-independent first).
    pub prog_ids: Vec<String>,
    factory: Factory,
}

/// Why activation failed.
#[derive(Clone, Debug, PartialEq)]
pub enum ActivationError {
    /// No class with this CLSID or ProgID (REGDB_E_CLASSNOTREG; VBA error 429).
    NotRegistered,
    /// The class exists and its factory refused.
    Factory(AutoError),
}

/// Classes by CLSID and by ProgID (compared without regard to case).
#[derive(Clone, Default)]
pub struct ClassTable {
    classes: Vec<ClassEntry>,
    by_clsid: HashMap<Guid, usize>,
    by_prog_id: HashMap<String, usize>,
}

impl ClassTable {
    /// An empty table.
    pub fn new() -> ClassTable {
        ClassTable::default()
    }
    /// The table every host starts from: `Excel.Application`, the descriptor's `Application`
    /// coclass, which answers with the model's own Application object.
    pub fn standard() -> ClassTable {
        let mut table = ClassTable::new();
        let descriptor = Descriptor::get();
        let clsid = descriptor
            .id("Application")
            .and_then(|id| Guid::parse(&descriptor.ty(id).guid))
            .expect("the descriptor describes the Application coclass"); // ubs:ignore - the bundled descriptor always holds it; a test pins it.
        table.register(clsid, &["Excel.Application", "Excel.Application.16"], Rc::new(|model| Ok(model.application())));
        table
    }
    /// Add a class. A later registration of the same CLSID or ProgID replaces the earlier one.
    pub fn register(&mut self, clsid: Guid, prog_ids: &[&str], factory: Factory) {
        let index = self.classes.len();
        self.classes.push(ClassEntry {
            clsid,
            prog_ids: prog_ids.iter().map(|p| (*p).to_string()).collect(),
            factory,
        });
        self.by_clsid.insert(clsid, index);
        for prog_id in prog_ids {
            self.by_prog_id.insert(prog_id.to_ascii_lowercase(), index);
        }
    }
    /// The class registered under `clsid`.
    pub fn by_clsid(&self, clsid: &Guid) -> Option<&ClassEntry> {
        self.by_clsid.get(clsid).map(|i| &self.classes[*i])
    }
    /// The class registered under `prog_id`.
    pub fn by_prog_id(&self, prog_id: &str) -> Option<&ClassEntry> {
        self.by_prog_id.get(&prog_id.to_ascii_lowercase()).map(|i| &self.classes[*i])
    }
    /// Resolve `name` as a ProgID, or as a CLSID in braces (`CreateObject("{...}")` style).
    pub fn resolve(&self, name: &str) -> Option<&ClassEntry> {
        self.by_prog_id(name).or_else(|| {
            let braced = name.trim().starts_with('{');
            braced.then(|| Guid::parse(name)).flatten().and_then(|g| self.by_clsid(&g))
        })
    }
}

impl ClassEntry {
    /// Make one instance over `model`.
    pub fn create(&self, model: &dyn ObjectModel) -> Result<ObjectRef, ActivationError> {
        (self.factory)(model).map_err(ActivationError::Factory)
    }
}

impl ClassTable {
    /// Activate the class `name` (ProgID or braced CLSID) over `model`.
    pub fn create(&self, name: &str, model: &dyn ObjectModel) -> Result<ObjectRef, ActivationError> {
        self.resolve(name).ok_or(ActivationError::NotRegistered)?.create(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Call;
    use crate::object::ObjectKey;
    use crate::value::AutoValue;

    struct Fixed;
    impl ObjectModel for Fixed {
        fn application(&self) -> ObjectRef {
            ObjectRef::new(Descriptor::get().id("_Application").unwrap(), ObjectKey::Application)
        }
        fn invoke(&self, _: &ObjectRef, _: &Call<'_>) -> Result<AutoValue, AutoError> {
            Ok(AutoValue::Empty)
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn standard_table_activates_excel_application_by_progid_and_clsid() {
        let table = ClassTable::standard();
        let app = Fixed.application();
        assert_eq!(table.create("excel.application", &Fixed), Ok(app.clone()));
        assert_eq!(table.create("Excel.Application.16", &Fixed), Ok(app.clone()));
        assert_eq!(table.create("{00024500-0000-0000-C000-000000000046}", &Fixed), Ok(app));
        assert_eq!(table.create("No.Such", &Fixed), Err(ActivationError::NotRegistered));
        assert_eq!(table.create("00024500-0000-0000-C000-000000000046", &Fixed), Err(ActivationError::NotRegistered));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_factory_refusal_is_the_activation_error() {
        let mut table = ClassTable::new();
        let clsid = Guid::parse("{11111111-2222-3333-4444-555555555555}").unwrap();
        table.register(clsid, &["Lib.Refuses"], Rc::new(|_| Err(AutoError::not_modelled("Lib.Refuses", "dc-8svfs.8"))));
        assert_eq!(
            table.create("Lib.Refuses", &Fixed),
            Err(ActivationError::Factory(AutoError::not_modelled("Lib.Refuses", "dc-8svfs.8")))
        );
        assert!(table.by_clsid(&clsid).is_some());
    }
}
