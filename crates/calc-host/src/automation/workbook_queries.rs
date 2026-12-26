//! `Workbook.Queries` and its queries (dc-3zb90): the texts of Power Query that a workbook holds. Macros list, copy, add
//! and change them, and they are saved with the workbook. Nothing here runs one: `Refresh` is refused by name.
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc::{CustomXmlPart, MASHUP, Mashup, MashupQuery};
use calc_object_model::BookPart;

const OWNER: &str = "dc-3zb90";
/// The item's ID where the file has none yet.
const ITEM: &str = "{3D0A4C1E-5B0F-4E55-9C46-6B1C0E7D2A51}";

fn failed() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

// What Excel answers for each refusal (tests/fixtures/workbook-queries).
fn bad_argument() -> AutoError {
    AutoError::excel(-2147024809, "The parameter is incorrect.")
}

fn no_such_name() -> AutoError {
    AutoError::excel(-2147319765, "Element not found.")
}

fn no_such_place() -> AutoError {
    AutoError::excel(-2147352565, "Invalid index.")
}

fn name_is_taken() -> AutoError {
    AutoError::excel(-2147467259, "Unspecified error")
}

fn text(value: &AutoValue) -> Result<String, AutoError> {
    value.as_text().ok_or_else(geometry::type_mismatch)
}

fn number(target: &ObjectRef) -> Result<u32, AutoError> {
    match target.key {
        ObjectKey::BookPart { part: BookPart::Query(number), .. } => Ok(number),
        _ => Err(geometry::type_mismatch()),
    }
}

/// The queries of the workbook, and the item that holds them, if any.
fn held(session: &HostSession) -> Result<(Mashup, Vec<CustomXmlPart>, Option<usize>), AutoError> {
    let unread = |why: String| AutoError::not_modelled(format!("The queries of this file: {why}"), OWNER);
    let parts = session.host().custom_xml_parts().map_err(|why| unread(why.to_string()))?;
    let at = parts.iter().position(|part| Mashup::holds(&part.content));
    let mashup = at.map_or_else(|| Ok(Mashup::default()), |at| Mashup::read(&parts[at].content)).map_err(unread)?;
    Ok((mashup, parts, at))
}

/// Whether a connection of the workbook brings the results of this query to a sheet.
fn loads(session: &HostSession, name: &str) -> Result<bool, AutoError> {
    let queries = session.host().queries().map_err(|why| AutoError::not_modelled(format!("The connections of this file: {why}"), OWNER))?;
    let place = format!("location={};", name.to_lowercase());
    Ok(queries.connections.iter().any(|own| own.source.get("connection").is_some_and(|text| {
        let text = format!("{};", text.to_lowercase().replace('"', ""));
        text.contains("microsoft.mashup") && text.contains(&place)
    })))
}

impl WorkbookAutomation {
    pub(super) fn register_workbook_queries(handlers: &mut Handlers<Self>) {
        handlers.on("Workbook", "Queries", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |_, meta| {
                Ok(AutoValue::Object(object("Queries", ObjectKey::BookPart { workbook: meta.workbook, part: BookPart::Queries })))
            })
        });
        handlers.on("Queries", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| Ok(AutoValue::I4(held(Self::session_of(access, c)?)?.0.queries.len() as i32)))
        });
        handlers.on("Queries", "FastCombine", Get, |m, t, c| {
            no_args(c)?;
            m.with_target(t, |access, _| Ok(AutoValue::Bool(held(Self::session_of(access, c)?)?.0.combines_freely())))
        });
        handlers.on("Queries", "FastCombine", Put, |m, t, c| {
            let [on] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let on = geometry::boolean(on)?;
            m.change_queries(t, |mashup| {
                mashup.combine_freely(on);
                Ok(())
            })
        });
        for (member, kind) in [("Item", Method), ("_Default", Get)] {
            handlers.on("Queries", member, kind, |m, t, c| {
                let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                m.with_target(t, |access, meta| {
                    let queries = held(Self::session_of(access, c)?)?.0;
                    let at = match index {
                        AutoValue::Text(name) => queries.find(&name.to_string_lossy()).ok_or_else(no_such_name)?,
                        index => usize::try_from(geometry::integer(index)? - 1).map_err(|_| no_such_place())?,
                    };
                    let query = queries.queries.get(at).ok_or_else(no_such_place)?;
                    Ok(m.text_query_object(meta.workbook, &query.name))
                })
            });
        }
        handlers.on("Queries", "Add", Method, |m, t, c| {
            if !(2..=3).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let description = match c.arg(2) {
                AutoValue::Missing | AutoValue::Empty => String::new(),
                value => text(value)?,
            };
            let query = MashupQuery { name: text(c.arg(0))?, formula: text(c.arg(1))?, description };
            if !Mashup::name_is_allowed(&query.name) {
                return Err(bad_argument());
            }
            m.change_queries(t, |mashup| {
                if mashup.find(&query.name).is_some() {
                    return Err(bad_argument());
                }
                mashup.add(query.clone());
                Ok(())
            })?;
            m.with_target(t, |_, meta| Ok(m.text_query_object(meta.workbook, &query.name)))
        });
        for member in ["Name", "_Default", "Formula", "Description"] {
            handlers.on("WorkbookQuery", member, Get, |m, t, c| {
                no_args(c)?;
                let name = m.query_name(t)?;
                m.with_target(t, |access, _| {
                    let queries = held(Self::session_of(access, c)?)?.0;
                    let query = &queries.queries[queries.find(&name).ok_or_else(no_such_name)?];
                    Ok(AutoValue::text(match c.member.name.as_str() {
                        "Formula" => &query.formula,
                        "Description" => &query.description,
                        _ => &query.name,
                    }))
                })
            });
            handlers.on("WorkbookQuery", member, Put, |m, t, c| {
                let [value] = c.args.as_slice() else { return Err(geometry::bad_count()) };
                let (name, value) = (m.query_name(t)?, text(value)?);
                m.change_queries(t, |mashup| {
                    let at = mashup.find(&name).ok_or_else(no_such_name)?;
                    match c.member.name.as_str() {
                        "Formula" => mashup.set_formula(at, &value),
                        "Description" => mashup.queries[at].description.clone_from(&value),
                        _ if !Mashup::name_is_allowed(&value) => return Err(bad_argument()),
                        _ if mashup.find(&value).is_some_and(|other| other != at) => return Err(name_is_taken()),
                        _ => mashup.rename(at, &value),
                    }
                    Ok(())
                })?;
                if matches!(c.member.name.as_str(), "Name" | "_Default") {
                    let runtime = m.runtime();
                    if let Some(own) = runtime.app.queries.borrow_mut().get_mut(number(t)? as usize) {
                        own.1 = value;
                    }
                }
                Ok(AutoValue::Empty)
            });
        }
        handlers.on("WorkbookQuery", "Delete", Method, |m, t, c| {
            if c.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            let name = m.query_name(t)?;
            if !matches!(c.arg(0), AutoValue::Missing | AutoValue::Bool(false)) && matches!(m.with_target(t, |access, _| Ok(AutoValue::Bool(loads(Self::session_of(access, c)?, &name)?)))?, AutoValue::Bool(true)) {
                return Err(AutoError::not_modelled("WorkbookQuery.Delete with its connection", OWNER));
            }
            m.change_queries(t, |mashup| {
                let at = mashup.find(&name).ok_or_else(no_such_name)?;
                mashup.remove(at);
                Ok(())
            })
        });
    }

    /// The object of a query: the same one each time it is asked for.
    fn text_query_object(&self, workbook: u64, name: &str) -> AutoValue {
        let runtime = self.runtime();
        let mut known = runtime.app.queries.borrow_mut();
        let at = known.iter().position(|(book, held)| *book == workbook && held == name).unwrap_or_else(|| {
            known.push((workbook, name.to_owned()));
            known.len() - 1
        });
        AutoValue::Object(object("WorkbookQuery", ObjectKey::BookPart { workbook, part: BookPart::Query(at as u32) }))
    }

    fn query_name(&self, target: &ObjectRef) -> Result<String, AutoError> {
        let runtime = self.runtime();
        let known = runtime.app.queries.borrow();
        known.get(number(target)? as usize).map(|(_, name)| name.clone()).ok_or_else(failed)
    }

    fn change_queries(&self, target: &ObjectRef, change: impl Fn(&mut Mashup) -> Result<(), AutoError>) -> Reply {
        self.with_write(|session| {
            self.validate(target, &*self.metadata()?)?;
            let (mut mashup, mut parts, at) = held(session)?;
            change(&mut mashup)?;
            let content = mashup.write();
            match at {
                Some(at) => parts[at].content = content,
                None => parts.push(CustomXmlPart { id: ITEM.to_owned(), content, schemas: vec![MASHUP.to_owned()] }),
            }
            session.set_custom_xml_parts(parts);
            Ok(AutoValue::Empty)
        })
    }
}
