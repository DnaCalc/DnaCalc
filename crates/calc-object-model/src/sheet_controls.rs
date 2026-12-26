//! The ActiveX controls that add-ins put on a sheet while the program runs: `OLEObjects.Add` with a `ClassType`.
//! The sheet holds a drawing object for each; the control and its window are the program's.
use crate::{AutoError, AutoValue};

/// The program's side of such controls. Without one `OLEObjects.Add` is refused.
pub trait SheetControlHost {
    /// Make a control of the class with this programmatic id, or class id in braces, out of sight. Its number.
    fn create(&self, class: &str) -> Result<u64, AutoError>;
    /// The control's own object, `OLEObject.Object`.
    fn object(&self, control: u64) -> Result<AutoValue, AutoError>;
    /// The control is no longer wanted.
    fn end(&self, control: u64);
}
