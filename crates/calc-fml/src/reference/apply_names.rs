//! Formulas > Define Name > Apply Names: a formula's references written as the names of their cells.

use super::{
    AxisRef, CellRef, ExternalBookRef, FormulaAnchor, NameDefinition, NameScope, ReferenceCatalog, ReferenceNotation, ReferenceOperand,
    ReferenceShape, SheetTarget, TableLookup, bind_references,
};
use calc_func::value::{GridArea, SheetId, parameter_names_equal};

/// Finds a worksheet by its name.
struct Sheets<'a>(&'a dyn Fn(&str) -> Option<SheetId>);

impl ReferenceCatalog for Sheets<'_> {
    fn sheet_named(&self, name: &str) -> Option<SheetId> {
        (self.0)(name)
    }

    fn defined_name(&self, _: &str, _: NameScope) -> NameDefinition {
        NameDefinition::NotModelled
    }

    fn table(&self, _: &str) -> TableLookup {
        TableLookup::NotModelled
    }

    fn table_containing(&self, _: calc_func::value::CellKey) -> TableLookup {
        TableLookup::NotModelled
    }

    fn sheet_span(&self, _: SheetId, _: SheetId) -> Option<Vec<SheetId>> {
        None
    }

    fn unknown_calls_are_names(&self) -> bool {
        false
    }

    fn workbook_name(&self) -> Option<&str> {
        None
    }

    fn external_sheet(&self, _: &ExternalBookRef, _: &str) -> Option<SheetId> {
        None
    }

    fn external_function_target(&self, _: &ExternalBookRef) -> Option<String> {
        None
    }

    fn external_name(&self, _: &ExternalBookRef, _: Option<&str>, _: &str) -> Option<String> {
        None
    }
}

fn absolute(operand: &ReferenceOperand) -> bool {
    let fixed = |at: AxisRef| matches!(at, AxisRef::Absolute(_));
    let cell = |at: CellRef| fixed(at.row) && fixed(at.column);
    match operand.shape {
        ReferenceShape::Cell(at) => cell(at),
        ReferenceShape::Area { first, last } => cell(first) && cell(last),
        ReferenceShape::Rows { first, last } | ReferenceShape::Columns { first, last } => fixed(first) && fixed(last),
        _ => false,
    }
}

/// The cells that a name with the definition `formula`, without its `=`, always stands for: one absolute reference
/// that names its worksheet.
pub fn named_area(formula: &str, at: FormulaAnchor, sheet: &dyn Fn(&str) -> Option<SheetId>) -> Option<GridArea> {
    let text = format!("={formula}");
    let tree = crate::parse_formula(&text);
    let sites = bind_references(&tree, ReferenceNotation::A1, at, &Sheets(sheet));
    let [site] = sites.as_slice() else { return None };
    let operand = site.binding.as_ref().ok().filter(|operand| matches!(operand.sheet, SheetTarget::Sheet(_)) && absolute(operand))?;
    let whole = site.span.start == 1 && site.span.end() == text.encode_utf16().count();
    (whole && !site.structured).then(|| operand.instantiate(at).ok()).flatten()
}

/// The formula `text`, with its `=`, with each reference that `name` names written as that name, `None` when there is
/// none. With `absolute_only` the relative references stay.
/// (`Range.ApplyNames`, learn.microsoft.com: `IgnoreRelativeAbsolute`.)
pub fn apply_names(
    text: &str,
    at: FormulaAnchor,
    sheet: &dyn Fn(&str) -> Option<SheetId>,
    absolute_only: bool,
    name: &dyn Fn(GridArea) -> Option<String>,
) -> Option<String> {
    let tree = crate::parse_formula(text);
    if !tree.diagnostics().is_empty() {
        return None;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    let mut found = false;
    for site in bind_references(&tree, ReferenceNotation::A1, at, &Sheets(sheet)).iter().rev() {
        let Ok(operand) = &site.binding else { continue };
        if site.structured || site.this_row || absolute_only && !absolute(operand) {
            continue;
        }
        let Some(name) = operand.instantiate(at).ok().and_then(name) else { continue };
        // There a LET name or a LAMBDA parameter of that spelling would be read.
        if crate::assist::local_bindings_at(&tree, text, site.span.start).iter().any(|own| parameter_names_equal(&own.name, &name)) {
            continue;
        }
        units.splice(site.span.start..site.span.end(), name.encode_utf16());
        found = true;
    }
    found.then(|| String::from_utf16(&units).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::CellKey;

    #[test]
    fn dc_sei2d__references_become_the_names_of_their_cells() {
        let (data, other) = (SheetId::from_parts(0, 1), SheetId::from_parts(1, 1));
        let sheet = |name: &str| match name {
            "Data" => Some(data),
            "My Other" => Some(other),
            _ => None,
        };
        let at = FormulaAnchor::new(CellKey::new(data, 5, 5).unwrap());
        let area = |formula: &str| named_area(formula, at, &sheet);
        let rate = area("Data!$B$1").unwrap();
        let sales = area("'My Other'!$A$2:$A$9").unwrap();
        assert_eq!((area("Data!B1"), area("$B$1"), area("Data!$B$1*2"), area("0.5")), (None, None, None, None));
        let name = |cells: GridArea| match cells {
            cells if cells == rate => Some("Rate".to_owned()),
            cells if cells == sales => Some("Sales".to_owned()),
            _ => None,
        };
        let applied = |text: &str, absolute_only| apply_names(text, at, &sheet, absolute_only, &name);
        assert_eq!(applied("=B1*SUM('My Other'!$A$2:$A$9)+B2", false).as_deref(), Some("=Rate*SUM(Sales)+B2"));
        assert_eq!(applied("=B1*$B$1", true).as_deref(), Some("=B1*Rate"));
        assert_eq!(applied("=\"é\"&Data!B1&\"B1\"", false).as_deref(), Some("=\"é\"&Rate&\"B1\""));
        assert_eq!(applied("=LET(Rate,B1,x,B1,Rate+x)", false).as_deref(), Some("=LET(Rate,Rate,x,B1,Rate+x)"));
        assert_eq!(applied("=LET(RATE,29,B1+RATE)+B1", false).as_deref(), Some("=LET(RATE,29,B1+RATE)+Rate"));
        assert_eq!(applied("=LAMBDA(rate,B1+rate)(29)", false), None);
        assert_eq!((applied("=B2+A2:A9", false), applied("=B1", true)), (None, None));
    }
}
