//! Worksheet entries for private procedures in opened workbook projects.
//!
//! The embedding API binds public handles. Generate a forwarding entry in the
//! same module, after the original project has compiled with its real visibility.
//! Both procedures execute in the one owning session. Original source and VBA
//! visibility are retained; these entry names never enter the worksheet registry
//! or the saved project. Argument defaults are applied by the ordinary adapter.
use super::{Error, OxTy, sym, type_name};
use std::collections::BTreeMap;

pub(super) type Bridges = BTreeMap<(String, String), calcvba_host::Procedure>;

#[derive(Clone)]
pub(super) struct Refusal {
    pub name: String,
    pub qualified_name: String,
    pub reason: &'static str,
}
#[derive(Default)]
pub(super) struct PrivateEntries {
    pub bridges: Bridges,
    pub refusals: Vec<Refusal>,
}

/// How the forwarding entry declares a value of this type, or `None` where a cell cannot pass one on. A `ByRef` argument needs
/// the very type of the procedure, so a Range is declared as one.
fn declared(engine: &calcvba_host::Module, ty: &OxTy) -> Option<String> {
    use calcvba_oxir::{ComInterface, ObjClass};
    match ty {
        OxTy::Bool | OxTy::Byte | OxTy::Integer | OxTy::Long | OxTy::LongLong | OxTy::Single | OxTy::Double
        | OxTy::Currency | OxTy::Date | OxTy::Str | OxTy::Variant | OxTy::Object(ObjClass::Untyped) => Some(type_name(ty)),
        OxTy::Object(ObjClass::ComIface(id) | ObjClass::Iface(id)) => {
            let ComInterface::Com(meta) = engine.com_interfaces().get(id.0)? else { return None };
            let own = crate::descriptor::interface_id_by_name("Range")
                .map(|range| crate::descriptor::bytes_to_com_iid(crate::descriptor::interface_iid_bytes(range)));
            (meta.iid.is_some() && (meta.iid == own || meta.iid == Some(crate::descriptor::typed_range_com_iid())))
                .then(|| "Excel.Range".to_string())
        }
        _ => None,
    }
}

pub(super) fn private_entries(
    manifest: &mut sym::SymbolProjectManifest,
    engine: &calcvba_host::Module,
) -> Result<PrivateEntries, Error> {
    let mut entries = PrivateEntries::default();
    let source = manifest
        .modules
        .iter()
        .map(|m| m.source.to_lowercase())
        .collect::<String>();
    let mut serial = 0u64;
    let procedures: Vec<_> = engine
        .procedures()
        .filter(|p| {
            p.visibility == calcvba_host::Visibility::Private
                && p.kind == calcvba_host::ProcedureKind::Function
                && manifest.modules.iter().any(|m| {
                    m.module_name == p.module && m.module_kind == sym::ModuleKind::Procedural
                })
        })
        .cloned()
        .collect();
    let mut generated = 0usize;
    for procedure in &procedures {
        if procedure
            .parameters
            .iter()
            .any(|p| p.param_array || p.array_element.is_some() || declared(engine, &p.ty).is_none())
            || !procedure.return_type.as_ref().is_some_and(|ty| declared(engine, ty).is_some())
        {
            // An unused private helper must not prevent supported UDFs from
            // running. Keep its real worksheet identity as a typed refusal;
            // neither bind an unsupported ABI nor execute any procedure prefix.
            entries.refusals.push(Refusal {
                name: procedure.name.clone(),
                qualified_name: format!("{}.{}", procedure.module, procedure.name),
                reason: "private worksheet entry with a signature outside the supported scalar carriers",
            });
            continue;
        }
        let name = loop {
            let name = format!("DnaCalcWorksheetPrivate{serial}");
            serial += 1;
            // Check all source, including comments/strings, so a generated name
            // cannot shadow any existing identifier. Serial names are unique.
            if !source.contains(&name.to_lowercase()) {
                break name;
            }
        };
        let parameters = procedure
            .parameters
            .iter()
            .map(|p| {
                format!(
                    "{} {} As {}",
                    if p.by_ref { "ByRef" } else { "ByVal" },
                    p.name,
                    declared(engine, &p.ty).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let arguments = procedure
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let returned = procedure.return_type.as_ref().expect("checked function result");
        let result = declared(engine, returned).unwrap_or_default();
        let set = if matches!(returned, OxTy::Object(_)) { "Set " } else { "" };
        let entry = format!(
            "\nPublic Function {name}({parameters}) As {result}\n {set}{name} = {}({arguments})\nEnd Function\n",
            procedure.name
        );
        generated += entry.len();
        if generated > 1_048_576 {
            return Err(Error::UnsupportedSignature(
                "private worksheet entries exceed the file-project source limit (dc-snz)".into(),
            ));
        }
        let module = manifest
            .modules
            .iter_mut()
            .find(|m| m.module_name == procedure.module)
            .ok_or_else(|| Error::Compile("private entry module disappeared".into()))?;
        module.source.push_str(&entry);
        entries
            .bridges
            .insert((procedure.module.clone(), name), procedure.clone());
    }
    Ok(entries)
}
