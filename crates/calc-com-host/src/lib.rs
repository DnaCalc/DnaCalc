//! Excel/Office COM projection of the one Rust object model and descriptor.
//! Vtables and IDispatch lower to the same Call; only COM-owned Office members live here.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-com-host is native-only");
#[cfg(all(windows, not(any(target_arch = "x86_64", target_arch = "x86"))))]
compile_error!("calc-com-host supports Windows x64 and x86");

mod addins;
pub mod registration;
#[cfg(any(windows, test, all(unix, target_arch = "x86_64")))]
mod arguments;
#[cfg(any(windows, all(unix, target_arch = "x86_64")))]
mod nesting;
pub use addins::{ComAddin, DiscoveryError, Registration, registered_addins};

#[cfg(test)]
mod layout_tests {
    use calc_object_model::{Descriptor, InterfaceId};
    include!(concat!(env!("OUT_DIR"), "/layouts.rs"));
    include!(concat!(env!("OUT_DIR"), "/foreign_coverage.rs"));

    /// Native-only: verifies that generated foreign-signature checks cover every descriptor parameter.
    #[test]
    fn every_foreign_parameter_has_a_descriptor_generated_type_check() {
        let d = Descriptor::get();
        for name in [
            "_IDTExtensibility2",
            "IRibbonExtensibility",
            "IRtdServer",
            "IRTDUpdateEvent",
        ] {
            let id = d.id(name).unwrap();
            let checked: Vec<_> = FOREIGN_PARAMETERS
                .iter()
                .filter(|(interface, _, _)| *interface == name)
                .collect();
            assert_eq!(checked.len(), d.members(id).len());
            for member in d.members(id) {
                assert!(
                    checked
                        .iter()
                        .any(|(_, slot, parameters)| Some(*slot) == member.slot
                            && *parameters == member.params.len())
                );
            }
        }
    }

    /// Native-only: checks the native COM build generator against the committed descriptor.
    #[test]
    fn every_generated_layout_has_exactly_the_described_slots() {
        let descriptor = Descriptor::get();
        assert!(!GENERATED_LAYOUTS.is_empty());
        for &(index, slots) in GENERATED_LAYOUTS {
            let id = InterfaceId(index);
            assert_eq!(descriptor.vtable_slots(id), Some(slots));
            for slot in 7..slots {
                assert!(
                    descriptor.member_by_slot(id, slot).is_some(),
                    "{} slot {slot}",
                    descriptor.ty(id).name
                );
            }
        }
        for name in [
            "_Application",
            "_Workbook",
            "Workbooks",
            "_Worksheet",
            "Range",
            "Window",
            "COMAddIns",
            "COMAddIn",
            "CommandBarPopup",
            "_CommandBarButton",
            "IAccessible",
        ] {
            let id = descriptor.id(name).unwrap();
            assert!(
                GENERATED_LAYOUTS.iter().any(|(index, _)| *index == id.0),
                "{name}"
            );
        }
    }
}

#[cfg(all(unix, target_arch = "x86_64"))]
pub mod sysv;
#[cfg(windows)]
mod application;
#[cfg(windows)]
pub use application::{NoWorksheetAddins, WorksheetAddins};
#[cfg(windows)]
mod automation;
#[cfg(windows)]
mod dispatch;
#[cfg(windows)]
mod enumeration;
#[cfg(windows)]
mod events;
#[cfg(windows)]
pub mod in_process;
#[cfg(windows)]
mod interfaces;
#[cfg(windows)]
mod office;
#[cfg(any(windows, test))]
mod pane_sizes;
#[cfg(windows)]
pub use office::TaskPanes;
#[cfg(windows)]
pub use pane_sizes::PanePlace;
#[cfg(windows)]
/// What holds the control that a [`TaskPanes`] made.
pub use windows::core::IUnknown;
#[cfg(windows)]
mod projection;
#[cfg(windows)]
pub use office::ComRibbon;
#[cfg(any(windows, test))]
mod picture;
#[cfg(all(windows, feature = "xll"))]
mod rtd_native;
#[cfg(windows)]
mod sheet_controls;
#[cfg(windows)]
pub use sheet_controls::SheetControlWindows;
#[cfg(windows)]
mod runtime;
#[cfg(all(windows, test))]
mod tests;
#[cfg(windows)]
mod typeinfo;
#[cfg(windows)]
mod values;
#[cfg(windows)]
pub use automation::{APPLICATION_CLSID, LocalAutomation, RefusingCalls, external_clients};
#[cfg(windows)]
pub use typeinfo::{identity, write_type_library};
#[cfg(windows)]
pub use projection::Projection;
#[cfg(all(windows, feature = "xll"))]
mod rtd;
#[cfg(all(windows, feature = "xll"))]
pub use rtd::{RtdClient, RtdInput, rtd_client};
