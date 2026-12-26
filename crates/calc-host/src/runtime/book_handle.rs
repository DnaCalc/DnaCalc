//! What the runtime's registry of open workbooks needs from a workbook's object model (HOST_LAYERS 5.4,
//! dc-qdgns). The registry holds `Weak<dyn BookHandle>`, so it names no object-model type and can move
//! below `automation`; [`WorkbookAutomation`](crate::automation::WorkbookAutomation) is one implementation.
use calc_object_model::{AutoError, AutoValue, Call, ObjectRef};

use crate::HostSession;

/// One open workbook as the runtime sees it.
pub trait BookHandle {
    /// The object model itself, where the handle is one.
    fn into_automation(self: std::rc::Rc<Self>) -> Option<std::rc::Rc<crate::automation::WorkbookAutomation>> {
        None
    }
    /// This workbook's identity in the runtime (the `ObjectKey::Workbook` id).
    fn book_identity(&self) -> Result<u64, AutoError>;
    /// The workbook's full name (path), empty when never saved.
    fn book_full_name(&self) -> Result<String, AutoError>;
    /// Whether the workbook's session is lent to a running macro or event.
    fn is_lent(&self) -> bool;
    /// One call on an object of this workbook, made from another workbook's macro.
    fn invoke_in(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue, AutoError>;
    /// A lease on `target` that another workbook held was given back.
    fn release_held(&self, target: &ObjectRef);
    /// The workbook's session changed; refresh what the handle reads from it.
    fn session_changed(&self, session: &HostSession);
    /// Run `call` on the session this workbook lent to the running macro or event (the loan the handler holds),
    /// or `None` when nothing is lent. A handler's own view command is served this way (HOST_LAYERS 5.8).
    fn with_loaned_session(
        &self,
        call: &mut dyn FnMut(&mut HostSession) -> Result<(), AutoError>,
    ) -> Option<Result<(), AutoError>>;
}
