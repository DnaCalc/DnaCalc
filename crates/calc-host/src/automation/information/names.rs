//! GET.NAME, GET.DEF, NAMES, LINKS and GET.LINK.INFO: the workbook's defined names and the workbooks it refers to.
use super::*;
use calc_doc_model::{DefinedName, NameScope};

/// What no name found is.
const NO_SUCH_NAME: Missing = Missing::Error(WorksheetErrorCode::Name);

/// The name as the program shows it: a built-in one, such as the print area, without its prefix.
fn shown(name: &DefinedName) -> &str {
    name.name.strip_prefix("_xlnm.").unwrap_or(&name.name)
}

impl Asking<'_> {
    /// Which names a function takes: 1 those that show, 2 the hidden ones, 3 all.
    fn visible(&mut self, operand: Option<&CalcValue>) -> Result<fn(&DefinedName) -> bool, Missing> {
        Ok(match self.count_of(operand)?.unwrap_or(1) {
            1 => |name| !name.hidden,
            2 => |name| name.hidden,
            3 => |_| true,
            _ => return Err(NO_SUCH_ITEM),
        })
    }

    /// What a name refers to, with its references in the R1C1 form.
    fn definition(&self, name: &DefinedName) -> Result<String, Missing> {
        let sheet = match name.scope {
            NameScope::Sheet(sheet) => sheet,
            _ => self.current_sheet()?,
        };
        let at = CellKey::new(sheet, 1, 1).map_err(|_| NO_SUCH_NAME)?;
        let formula = name.formula.strip_prefix('=').unwrap_or(&name.formula);
        self.host.formula_text_r1c1(formula, at).ok_or_else(|| unmodelled(format!("the definition of {} in the R1C1 form", name.name)))
    }

    /// GET.NAME(name, whether to answer if it belongs to one sheet and not its definition). A name without `!` is one of
    /// the macro sheet, which an add-in does not have.
    pub(super) fn get_name(&mut self, operands: &[CalcValue]) -> Answer {
        let asked = self.text_of(operands.first())?.ok_or(NO_SUCH_ITEM)?;
        let scope = self.count_of(operands.get(1))?.is_some_and(|kind| kind != 0);
        let (home, name) = asked.rsplit_once('!').ok_or(NO_SUCH_NAME)?;
        let home = home.trim_matches('\'').replace("''", "'");
        let sheet = if home.is_empty() { self.current_sheet()? } else { self.sheet_of(Some(&text(&home)))?.0 };
        let names = self.host.defined_names();
        let named = |scope: fn(&NameScope, SheetId) -> bool| {
            names.iter().find(|own| scope(&own.scope, sheet) && calc_value::workbook_names_equal(shown(own), name))
        };
        let own = named(|scope, sheet| matches!(scope, NameScope::Sheet(own) if own == &sheet))
            .or_else(|| named(|scope, _| !matches!(scope, NameScope::Sheet(_)))).ok_or(NO_SUCH_NAME)?;
        if scope {
            return Ok(CalcValue::logical(matches!(own.scope, NameScope::Sheet(_))));
        }
        // Microsoft's page: on a sheet whose contents are protected the definition is #N/A.
        if self.host.sheet_limits(sheet).is_some() {
            return Err(NOT_AVAILABLE);
        }
        let definition = self.definition(own)?;
        // The references of a sheet's own name to its sheet are without the sheet.
        let NameScope::Sheet(sheet) = own.scope else { return Ok(text(&definition)) };
        let home = format!("{}!", calc_fml::reference::format_sheet_qualifier(&self.sheet_text(sheet)?));
        Ok(text(&definition.replace(&home, "")))
    }

    /// GET.DEF(definition, sheet, kinds of name): the first name that is defined so.
    pub(super) fn get_def(&mut self, operands: &[CalcValue]) -> Answer {
        let asked = self.text_of(operands.first())?.ok_or(NO_SUCH_ITEM)?;
        let (sheet, _) = self.sheet_of(operands.get(1))?;
        let visible = self.visible(operands.get(2))?;
        let plain = |formula: &str| formula.trim_start_matches('=').replace(' ', "").to_uppercase();
        let own = calc_fml::reference::format_sheet_qualifier(&self.sheet_text(sheet)?);
        let (asked, home) = (plain(&asked), format!("{}!", plain(&own)));
        for name in self.sorted(Some(sheet), visible) {
            let definition = plain(&self.definition(name)?);
            if definition == asked || definition.replace(&home, "") == asked {
                return Ok(text(shown(name)));
            }
        }
        Err(NO_SUCH_NAME)
    }

    /// The names of the workbook and of `sheet`, or of all its sheets, in their alphabetic order.
    fn sorted(&self, sheet: Option<SheetId>, visible: fn(&DefinedName) -> bool) -> Vec<&DefinedName> {
        let own = |name: &&DefinedName| visible(name) && !matches!(name.scope, NameScope::Sheet(own) if sheet.is_some_and(|sheet| own != sheet));
        let mut names: Vec<_> = self.host.defined_names().iter().filter(own).collect();
        names.sort_by_key(|name| shown(name).to_lowercase());
        names
    }

    /// NAMES(workbook, kinds, pattern).
    pub(super) fn names(&mut self, operands: &[CalcValue]) -> Answer {
        // A workbook that is named gives the names of all its sheets.
        let (sheet, names_book) = self.sheet_of(operands.first())?;
        let sheet = Some(sheet).filter(|_| !names_book);
        let visible = self.visible(operands.get(1))?;
        let pattern = self.text_of(operands.get(2))?;
        let mut names: Vec<_> = self.sorted(sheet, visible).into_iter().map(shown).filter(|name| fits(name, pattern.as_deref())).collect();
        names.dedup();
        across(names.into_iter().map(text))
    }

    /// LINKS(workbook, kind): the workbooks that formulas refer to. An open one is given by its name alone, a closed
    /// one with its folder.
    pub(super) fn links(&mut self, operands: &[CalcValue]) -> Answer {
        self.this_book(operands.first())?;
        match self.count_of(operands.get(1))?.unwrap_or(1) {
            1 => {}
            // DDE links, and the editions of a Macintosh.
            2..=6 => return Err(NOT_AVAILABLE),
            _ => return Err(NO_SUCH_ITEM),
        }
        let definitions = self.host.model().definitions();
        if definitions.has_unread_external_books() {
            return Err(unmodelled("a link of this workbook that could not be read"));
        }
        let folder = self.host.file.as_ref().and_then(|file| file.folder.clone()).unwrap_or_default();
        let full = format!("{folder}{}", self.book_text());
        let mut paths = Vec::new();
        for (_, book) in definitions.external_books() {
            // In BIFF, a single space marks an unused supporting link (MS-XLS SupBook).
            if book.target.as_deref() == Some(" ") && book.absolute_target.is_none() {
                continue;
            }
            let path = external_book_path(book, &full).ok_or_else(|| unmodelled("the path of a workbook this one refers to"))?;
            let name = book_name(&path).to_owned();
            paths.push(if self.program.open_book(&name) { name } else { path });
        }
        paths.sort_by_key(|path| path.to_lowercase());
        across(paths.iter().map(|path| text(path)))
    }

    /// GET.LINK.INFO tells of DDE links only, and #VALUE! says that the workbook has no such link.
    pub(super) fn get_link_info(&mut self, operands: &[CalcValue]) -> Answer {
        self.text_of(operands.first())?;
        if self.host.model().definitions().has_unread_external_books() {
            return Err(unmodelled("a DDE link"));
        }
        Err(NO_SUCH_ITEM)
    }
}
