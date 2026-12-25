//! `Application.Dialogs` and `Dialog.Show` (dc-3zb90): Open, Save As, Print and Print Preview, which the page can
//! show. Every other built-in dialog is refused by its number.
use super::*;
use InvokeKind::{Get, Method};

const DIALOGS: &str = "dc-3zb90";
/// Marks the key of a `Dialog`; its low bits are the XlBuiltInDialog number.
const MARK: u64 = 0x4449_0000_0000_0000;

/// `Dialogs.Count` in Excel 16.0.20625: more than the numbers that XlBuiltInDialog names.
const COUNT: i32 = 1531;

const OPEN: i64 = 1;
const SAVE_AS: i64 = 5;
const PRINT: i64 = 8;
const PRINT_PREVIEW: i64 = 222;

impl WorkbookAutomation {
    pub(super) fn register_built_in_dialogs(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "Dialogs", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("Dialogs", ObjectKey::Application))))
        });
        handlers.on("Dialogs", "Count", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(COUNT)));
        for member in ["Item", "_Default"] {
            handlers.on("Dialogs", member, Get, |_, _, c| {
                let [number] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let number = geometry::integer(number)?;
                if !dialogs().any(|held| held == number) {
                    return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
                }
                Ok(AutoValue::Object(object("Dialog", ObjectKey::Host(MARK | number.unsigned_abs()))))
            });
        }
        handlers.on("Dialog", "Show", Method, Self::show_dialog);
    }

    /// True for OK and False for Cancel.
    fn show_dialog(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let ObjectKey::Host(key) = target.key else { return Err(geometry::type_mismatch()) };
        let number = (key & !MARK) as i64;
        let given = call.args.iter().rposition(|value| !value.is_missing()).map_or(0, |last| last + 1);
        let named = match call.arg(0) {
            AutoValue::Missing | AutoValue::Empty => None,
            value => Some(value.as_text().ok_or_else(geometry::type_mismatch)?),
        };
        // Each dialog takes its own arguments: the first of the two file dialogs is the file's name.
        let takes = if matches!(number, OPEN | SAVE_AS) { 1 } else { 0 };
        if matches!(number, OPEN | SAVE_AS | PRINT | PRINT_PREVIEW) && given > takes {
            return Err(AutoError::not_modelled(format!("Dialog.Show of built-in dialog {number} with {given} arguments"), DIALOGS));
        }
        let application = self.application();
        let of_application = |name: &str| match self.invoke_named(&application, name, Get, &[])? {
            AutoValue::Object(held) => Ok(held),
            _ => Err(AutoError::excel(1004, "Show method of Dialog class failed")),
        };
        match number {
            OPEN => {
                if named.is_some() {
                    return Err(AutoError::not_modelled("The Open dialog with a file name filled in", DIALOGS));
                }
                match self.invoke_named(&application, "GetOpenFilename", Method, &[])? {
                    AutoValue::Text(path) => {
                        self.invoke_named(&of_application("Workbooks")?, "Open", Method, &[AutoValue::Text(path)])?;
                        Ok(AutoValue::Bool(true))
                    }
                    _ => Ok(AutoValue::Bool(false)),
                }
            }
            SAVE_AS => {
                let suggested: Vec<_> = named.iter().map(|name| AutoValue::text(name)).collect();
                match self.invoke_named(&application, "GetSaveAsFilename", Method, &suggested)? {
                    AutoValue::Text(path) => {
                        self.invoke_named(&of_application("ActiveWorkbook")?, "SaveAs", Method, &[AutoValue::Text(path)])?;
                        Ok(AutoValue::Bool(true))
                    }
                    _ => Ok(AutoValue::Bool(false)),
                }
            }
            PRINT | PRINT_PREVIEW => {
                let member = if number == PRINT { "PrintOut" } else { "PrintPreview" };
                self.invoke_named(&of_application("ActiveSheet")?, member, Method, &[])?;
                Ok(AutoValue::Bool(true))
            }
            _ => Err(AutoError::not_modelled(format!("Dialog.Show of built-in dialog {number}"), DIALOGS)),
        }
    }
}

/// The numbers of the built-in dialogs.
fn dialogs() -> impl Iterator<Item = i64> {
    let held = Descriptor::get().enumerations("Excel").iter().find(|held| held.name == "XlBuiltInDialog");
    held.into_iter().flat_map(|held| &held.members).map(|member| i64::from(member.value))
}
