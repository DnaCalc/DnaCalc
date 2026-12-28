//! `Application.Toolbars` (dc-3zb90): the toolbars from before Office 97, which macros still hide and show. Excel
//! 16.0.20729 lists fourteen of its own and gives five of them a name; those, and the ones that a macro adds, are command
//! bars too.
use super::*;
use InvokeKind::{Get, Method, Put};

const NAMED: [&str; 5] = ["Standard", "Formatting", "PivotTable", "Chart", "Drawing"];
/// How many toolbars are Excel's own.
const OWN: usize = 14;

fn toolbar(name: &str) -> Reply {
    Ok(AutoValue::Object(object("Toolbar", ObjectKey::Toolbar(name.to_owned()))))
}

/// The name of the command bar that the toolbar is; empty for one of Excel's that has none.
fn bar_of(target: &ObjectRef) -> Result<&str, AutoError> {
    let ObjectKey::Toolbar(name) = &target.key else { return Err(geometry::type_mismatch()) };
    Ok(name)
}

fn out_of_range() -> AutoError {
    AutoError::excel(9, "Subscript out of range")
}

impl WorkbookAutomation {
    pub(super) fn register_toolbars(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "Toolbars", Get, |m, t, c| {
            let list = object("Toolbars", ObjectKey::Application);
            m.with_app_target(t, |_| if c.args.is_empty() { Ok(AutoValue::Object(list.clone())) } else { m.toolbar_item(&list, c) })
        });
        handlers.on("Toolbars", "Count", Get, |m, _, c| {
            no_args(c)?;
            Ok(AutoValue::I4((OWN + m.added_toolbars()?.len()) as i32))
        });
        handlers.on("Toolbars", "Item", Get, Self::toolbar_item);
        handlers.on("Toolbars", "_Default", Get, Self::toolbar_item);
        handlers.on("Toolbars", "Add", Method, |m, _, c| {
            let AutoValue::Object(bar) = m.invoke_named(&m.command_bars_object()?, "Add", Method, &c.args)? else { return Err(geometry::type_mismatch()) };
            let name = m.invoke_named(&bar, "Name", Get, &[])?.as_text().ok_or_else(geometry::type_mismatch)?;
            toolbar(&name)
        });
        handlers.on("Toolbar", "Name", Get, |_, t, c| {
            no_args(c)?;
            Ok(AutoValue::text(bar_of(t)?))
        });
        handlers.on("Toolbar", "BuiltIn", Get, |_, t, c| {
            no_args(c)?;
            let name = bar_of(t)?;
            Ok(AutoValue::Bool(name.is_empty() || NAMED.contains(&name)))
        });
        handlers.on("Toolbar", "Visible", Get, |m, t, c| {
            no_args(c)?;
            match bar_of(t)? {
                "" => Ok(AutoValue::Bool(false)),
                name => m.invoke_named(&m.command_bar(name)?, "Visible", Get, &[]),
            }
        });
        handlers.on("Toolbar", "Visible", Put, |m, t, c| {
            let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            match bar_of(t)? {
                // They are hidden, and there is nothing of them to show.
                "" if !geometry::boolean(value)? => Ok(AutoValue::Empty),
                "" => Err(AutoError::not_modelled("showing a toolbar that has no name", "dc-3zb90")),
                name => m.invoke_named(&m.command_bar(name)?, "Visible", Put, &[value.clone()]),
            }
        });
        handlers.on("Toolbar", "Delete", Method, |m, t, c| {
            no_args(c)?;
            match bar_of(t)? {
                name if !name.is_empty() && !NAMED.contains(&name) => m.invoke_named(&m.command_bar(name)?, "Delete", Method, &[]),
                _ => Err(AutoError::excel(1004, "Delete method of Toolbar class failed")),
            }
        });
    }

    fn command_bar(&self, name: &str) -> Result<ObjectRef, AutoError> {
        match self.invoke_named(&self.command_bars_object()?, "Item", Get, &[AutoValue::text(name)])? {
            AutoValue::Object(bar) => Ok(bar),
            _ => Err(out_of_range()),
        }
    }

    fn command_bars_object(&self) -> Result<ObjectRef, AutoError> {
        match self.invoke_named(&self.application(), "CommandBars", Get, &[])? {
            AutoValue::Object(bars) => Ok(bars),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// The names of the toolbars that macros and add-ins made.
    fn added_toolbars(&self) -> Result<Vec<String>, AutoError> {
        let bars = self.command_bars_object()?;
        let count = geometry::integer(&self.invoke_named(&bars, "Count", Get, &[])?)?;
        let mut names = Vec::new();
        for index in 1..=count {
            let AutoValue::Object(bar) = self.invoke_named(&bars, "Item", Get, &[AutoValue::I4(index as i32)])? else { continue };
            // msoBarTypeNormal
            if matches!(self.invoke_named(&bar, "BuiltIn", Get, &[])?, AutoValue::Bool(false))
                && geometry::integer(&self.invoke_named(&bar, "Type", Get, &[])?)? == 0
                && let Some(name) = self.invoke_named(&bar, "Name", Get, &[])?.as_text()
            {
                names.push(name);
            }
        }
        Ok(names)
    }

    fn toolbar_item(&self, _target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [index] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let added = self.added_toolbars()?;
        if let Some(name) = index.as_text() {
            let named = NAMED.iter().map(|own| (*own).to_owned()).chain(added).find(|own| own.eq_ignore_ascii_case(&name));
            return toolbar(&named.ok_or_else(out_of_range)?);
        }
        let place = usize::try_from(geometry::integer(index)?).ok().and_then(|number| number.checked_sub(1)).ok_or_else(out_of_range)?;
        match (NAMED.get(place), place.checked_sub(OWN)) {
            (Some(name), _) => toolbar(name),
            (None, None) => toolbar(""),
            (None, Some(place)) => toolbar(added.get(place).ok_or_else(out_of_range)?),
        }
    }
}
