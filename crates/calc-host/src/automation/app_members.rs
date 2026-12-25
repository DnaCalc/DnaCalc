//! What a program asks of the application itself (dc-3zb90): the custom lists, Office's own folders, the languages, and
//! the settings objects whose values only a window uses (`kept.rs` holds those values).
use super::range_facts::RANGES;
use super::*;
use InvokeKind::{Get, Method, Put};

fn refused(call: &Call<'_>) -> AutoError {
    AutoError::excel(1004, format!("{} method of Application class failed", call.member.name))
}

/// The lists Excel has before anybody adds one: File > Options > Advanced > Edit Custom Lists.
fn built_in_lists() -> impl Iterator<Item = Vec<String>> {
    super::sort_object::BUILT_IN_ORDERS.iter().map(|list| list.split(',').map(str::to_owned).collect())
}

fn text_array(words: &[String]) -> AutoValue {
    AutoValue::Array(Box::new(AutoArray::vector(1, words.iter().map(|word| AutoValue::text(word)).collect())))
}

/// The words of a list as an array gives them.
fn words(value: &AutoValue) -> Option<Vec<String>> {
    let AutoValue::Array(array) = value else { return None };
    let words: Vec<String> = array.values.iter()
        .filter(|value| !matches!(value, AutoValue::Empty | AutoValue::Missing))
        .map(|value| match value {
            AutoValue::R8(number) => Some(number.to_string()),
            value => value.as_text().or_else(|| geometry::integer(value).ok().map(|number| number.to_string())),
        })
        .collect::<Option<_>>()?;
    (!words.is_empty()).then_some(words)
}

fn same(one: &[String], other: &[String]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.to_lowercase() == other.to_lowercase())
}

impl WorkbookAutomation {
    /// All custom lists in the order of their numbers: Excel's own, then those that programs added.
    pub(super) fn custom_lists(&self) -> Vec<Vec<String>> {
        built_in_lists().chain(self.runtime().app.custom_lists.borrow().iter().cloned()).collect()
    }

    pub(super) fn register_app_members(handlers: &mut Handlers<Self>) {
        handlers.on("Application", "CustomListCount", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::I4(m.custom_lists().len() as i32)))
        });
        handlers.on("Application", "GetCustomListContents", Method, |m, t, c| {
            let [number] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let at = usize::try_from(geometry::integer(number)? - 1).map_err(|_| refused(c))?;
            m.with_app_target(t, |_| m.custom_lists().get(at).map(|list| text_array(list)).ok_or_else(|| refused(c)))
        });
        handlers.on("Application", "GetCustomListNum", Method, |m, t, c| {
            let [list] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let wanted = words(list).ok_or_else(geometry::type_mismatch)?;
            m.with_app_target(t, |_| {
                let found = m.custom_lists().iter().position(|list| same(list, &wanted));
                Ok(AutoValue::I4(found.map_or(0, |at| at as i32 + 1)))
            })
        });
        handlers.on("Application", "AddCustomList", Method, Self::add_custom_list);
        handlers.on("Application", "DeleteCustomList", Method, |m, t, c| {
            let [number] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let own = usize::try_from(geometry::integer(number)? - 1)
                .ok()
                .and_then(|at| at.checked_sub(super::sort_object::BUILT_IN_ORDERS.len()));
            m.with_app_target(t, |_| {
                let runtime = m.runtime();
                let mut lists = runtime.app.custom_lists.borrow_mut();
                let at = own.filter(|at| *at < lists.len()).ok_or_else(|| refused(c))?;
                lists.remove(at);
                Ok(AutoValue::Empty)
            })
        });

        // A program that is installed has a folder. Elsewhere macros see the one of Excel for Windows.
        handlers.on("Application", "Path", Get, |m, t, c| match m.delegate(t, c) {
            Err(AutoError::NotModelled { .. }) => Ok(AutoValue::text(r"C:\Program Files\Microsoft Office\root\Office16")),
            path => path,
        });
        for member in ["StartupPath", "TemplatesPath", "NetworkTemplatesPath", "UserLibraryPath", "LibraryPath"] {
            handlers.on("Application", member, Get, Self::office_folder);
        }
        for member in ["ErrorCheckingOptions", "AutoRecover", "RTD"] {
            handlers.on("Application", member, Get, |m, t, c| {
                no_args(c)?;
                m.with_app_target(t, |_| Ok(AutoValue::Object(object(&c.member.name, ObjectKey::Application))))
            });
        }
        // Real-time data arrives by itself, and its servers stay connected.
        for member in ["RefreshData", "RestartServers"] {
            handlers.on("RTD", member, Method, |_, _, c| no_args(c).map(|()| AutoValue::Empty));
        }
        handlers.on("AutoRecover", "Path", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::text(&m.user_folder(&["AppData", "Roaming", "Microsoft", "Excel"], true))))
        });

        handlers.on("Application", "LanguageSettings", Get, |m, t, c| {
            no_args(c)?;
            m.with_app_target(t, |_| Ok(AutoValue::Object(object("Office.LanguageSettings", ObjectKey::Application))))
        });
        // MsoAppLanguageID: installation, screen, help, execution mode. DNA Calc speaks US English.
        handlers.on("Office.LanguageSettings", "LanguageID", Get, |_, _, c| {
            let [id] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            match geometry::integer(id)? {
                1..=4 => Ok(AutoValue::I4(1033)),
                _ => Err(AutoError::excel(5, "Invalid procedure call or argument")),
            }
        });
        handlers.on("Office.LanguageSettings", "LanguagePreferredForEditing", Get, |_, _, c| {
            let [id] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            Ok(AutoValue::Bool(geometry::integer(id)? == 1033))
        });

        // Nothing waits here for a person's Esc, or for a query that runs beside the calculation.
        handlers.on("Application", "CheckAbort", Method, |_, _, _| Ok(AutoValue::Empty));
        handlers.on("Application", "CalculateUntilAsyncQueriesDone", Method, |m, t, c| {
            no_args(c)?;
            m.invoke_named(t, "Calculate", Method, &[])
        });
        // Typed numbers get no fixed decimals, and new sheets read from left to right.
        handlers.on("Application", "FixedDecimal", Get, |_, _, c| no_args(c).map(|()| AutoValue::Bool(false)));
        handlers.on("Application", "FixedDecimal", Put, |_, _, c| match c.args.as_slice() {
            [value] if !geometry::boolean(value)? => Ok(AutoValue::Empty),
            [_] => Err(AutoError::not_modelled("Application.FixedDecimal = True", RANGES)),
            _ => Err(geometry::bad_count()),
        });
        const XL_LTR: i64 = -5003;
        handlers.on("Application", "DefaultSheetDirection", Get, |_, _, c| no_args(c).map(|()| AutoValue::I4(XL_LTR as i32)));
        handlers.on("Application", "DefaultSheetDirection", Put, |_, _, c| match c.args.as_slice() {
            [value] if geometry::integer(value)? == XL_LTR => Ok(AutoValue::Empty),
            [_] => Err(AutoError::not_modelled("Application.DefaultSheetDirection = xlRTL", RANGES)),
            _ => Err(geometry::bad_count()),
        });
    }

    /// `AddCustomList(ListArray, ByRow)`: one list from an array, or one from each column or row of a range.
    fn add_custom_list(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let lists: Vec<Vec<String>> = match call.arg(0) {
            AutoValue::Object(range) => {
                let given = super::range_edits::optional_bool(call.arg(1), false)?;
                let stated = !matches!(call.arg(1), AutoValue::Missing | AutoValue::Empty);
                let AutoValue::Array(cells) = self.invoke_named(range, "Value2", Get, &[])? else {
                    return Err(refused(call));
                };
                let (rows, columns) = cells.grid_size();
                let by_row = if stated { given } else { columns > rows };
                let (count, length) = if by_row { (rows, columns) } else { (columns, rows) };
                let at = |list: u32, item: u32| {
                    let (row, column) = if by_row { (list, item) } else { (item, list) };
                    cells.values[(row * columns + column) as usize].clone()
                };
                (0..count)
                    .filter_map(|list| words(&AutoValue::Array(Box::new(AutoArray::vector(1, (0..length).map(|item| at(list, item)).collect())))))
                    .collect()
            }
            value => vec![words(value).ok_or_else(geometry::type_mismatch)?],
        };
        self.with_app_target(target, |_| {
            let held = self.custom_lists();
            if lists.is_empty() {
                return Err(refused(call));
            }
            // Excel takes a list that it has, and does not hold it twice (16.0.20729).
            let new = lists.iter().filter(|new| !held.iter().any(|list| same(list, new)));
            self.runtime().app.custom_lists.borrow_mut().extend(new.cloned());
            Ok(AutoValue::Empty)
        })
    }

    /// A folder below the home folder of the person, which is the one above their documents.
    fn user_folder(&self, below: &[&str], ended: bool) -> String {
        let separator = self.host.path_separator();
        let documents = self.host.default_file_path().unwrap_or(r"C:\Users\Browser\Documents");
        let documents = documents.trim_end_matches(['\\', '/']);
        let home = documents.rsplit_once(['\\', '/']).map_or(documents, |(home, _)| home);
        let mut path = home.to_owned();
        for folder in below {
            path.push_str(separator);
            path.push_str(folder);
        }
        if ended {
            path.push_str(separator);
        }
        path
    }

    /// Office's folders, where Excel for Windows has them. Excel ends two of them with a separator.
    fn office_folder(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.with_app_target(target, |_| {
            Ok(AutoValue::text(&match call.member.name.as_str() {
                "StartupPath" => self.user_folder(&["AppData", "Roaming", "Microsoft", "Excel", "XLSTART"], false),
                "TemplatesPath" => self.user_folder(&["AppData", "Roaming", "Microsoft", "Templates"], true),
                "UserLibraryPath" => self.user_folder(&["AppData", "Roaming", "Microsoft", "AddIns"], true),
                "NetworkTemplatesPath" => String::new(),
                _ => {
                    let program = self.invoke_named(target, "Path", Get, &[])?.as_text().unwrap_or_default();
                    let separator = if program.contains('/') { "/" } else { "\\" };
                    format!("{}{separator}LIBRARY", program.trim_end_matches(['\\', '/']))
                }
            }))
        })
    }
}
