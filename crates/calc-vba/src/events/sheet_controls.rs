//! Worksheet ActiveX code names are members of the containing VBA document class.
//! https://learn.microsoft.com/en-us/office/vba/excel/concepts/controls-dialogboxes-forms/using-activex-controls-on-sheets

use calc_object_model::descriptor::{Descriptor, Guid, InvokeKind, TypeKind};
use calcvba_symbol::model::fold_identifier;
use calcvba_syntax::{SyntaxKind, lexer::tokenize};
use std::{collections::BTreeSet, fmt::Write};

#[derive(Clone, Debug)]
pub(super) struct Member {
    pub(super) name: String,
    pub(super) class: Option<&'static str>,
    default_property: Option<&'static str>,
}

pub(super) fn members(controls: impl IntoIterator<Item = (String, Option<String>)>) -> Vec<Member> {
    let descriptor = Descriptor::get();
    let mut seen = BTreeSet::new();
    controls
        .into_iter()
        .filter_map(|(name, clsid)| {
            if !matches!(
                tokenize(&name).as_slice(),
                [(SyntaxKind::Ident, _), (SyntaxKind::Eof, _)]
            ) || name.chars().count() > 255
                || !seen.insert(fold_identifier(&name))
            {
                return None;
            }
            let class_id = clsid
                .as_deref()
                .and_then(Guid::parse)
                .and_then(|guid| descriptor.by_guid(&guid))
                .filter(|&id| {
                    descriptor.ty(id).kind == TypeKind::Coclass
                        && descriptor.library(id).name == "MSForms"
                });
            let class = class_id.map(|id| descriptor.ty(id).name.as_str());
            let default_property = class_id
                .and_then(|id| {
                    descriptor.member_by_dispid(
                        descriptor.default_interface(id),
                        0,
                        InvokeKind::Put,
                    )
                })
                .filter(|member| member.arguments().count() == 1)
                .map(|member| member.name.as_str());
            Some(Member {
                name,
                class,
                default_property,
            })
        })
        .collect()
}

pub(super) fn append_properties(source: &mut String, members: &[Member]) {
    for Member {
        name,
        class,
        default_property,
    } in members
    {
        let class = class.map_or_else(|| "Object".to_owned(), |class| format!("MSForms.{class}"));
        // VBA requires a Get/Let pair to agree on the value type. Variant lets
        // the getter return the control object and the setter receive a scalar.
        let return_type = if default_property.is_some() {
            "Variant"
        } else {
            &class
        };
        let owner = if name.eq_ignore_ascii_case("sheetHost") {
            "owner"
        } else {
            "sheetHost"
        };
        // Resolve the property on the host's worksheet interface. A call on Me
        // looks for the member on the VBA document class itself.
        write!(
            source,
            concat!(
                "\r\nPublic Property Get {}() As {}\r\n",
                " Dim {} As Excel.Worksheet\r\n",
                " Set {} = Me\r\n",
                " Set {} = VBA.CallByName({}, \"{}\", VBA.vbGet)\r\n",
                "End Property\r\n"
            ),
            name, return_type, owner, owner, name, owner, name
        )
        .expect("writing to a String");
        if let Some(property) = default_property {
            // An unqualified Let on a control targets its default property,
            // for example CheckBox.Value. Resolve the same control first.
            write!(
                source,
                concat!(
                    "Public Property Let {}(ByVal newValue As Variant)\r\n",
                    " Dim target As {}\r\n",
                    " Set target = Me.{}\r\n",
                    " target.{} = newValue\r\n",
                    "End Property\r\n"
                ),
                name, class, name, property
            )
            .expect("writing to a String");
        }
    }
}
