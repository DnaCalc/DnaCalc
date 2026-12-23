//! A person's ribbon settings file (`Excel.officeUI`, `.exportedUI`), kept whole for a connection.
//!
//! [`read`] parses the file with `calc_doc::OfficeUi` and says what it holds in the contract's terms.
//! [`write`] applies a page's edits to a copy of the kept file and gives the bytes; unedited bytes are the
//! ones that were read. Nothing in such a file is run, and an edit cannot set a callback.

use calc_doc::{OfficeUi, RibbonKind, UiElement, UiId, UiPlace};
use calc_skin::{CustomizationFormat, Refusal, UiAnchor, UiCustomization, UiEdit, UiItem, UiName, UiToolbar, is_callback_attribute};

/// The file a connection read last, or wrote last.
pub(crate) struct Kept {
    pub(crate) revision: String,
    file: OfficeUi,
}

fn refused(reason: impl Into<String>) -> Refusal {
    Refusal::Invalid { reason: reason.into() }
}

/// A name for these bytes: their length and an FNV-1a hash. It tells one kept file from another; it is no
/// protection against a made-up file.
fn revision(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:x}-{hash:016x}", bytes.len())
}

fn name(id: &UiId) -> UiName {
    match id {
        UiId::BuiltIn(name) => UiName::BuiltIn(name.clone()),
        UiId::Custom(name) => UiName::Custom(name.clone()),
        UiId::Qualified { namespace, name } => UiName::Qualified { namespace: namespace.clone(), name: name.clone() },
    }
}

fn place(path: &[u32]) -> String {
    if path.is_empty() { "customUI".to_owned() } else { format!("customUI/{}", path.iter().map(u32::to_string).collect::<Vec<_>>().join("/")) }
}

struct Reading<'a> {
    grammar: &'a str,
    diagnostics: Vec<String>,
}

impl Reading<'_> {
    fn ours(&self, element: &UiElement) -> bool {
        element.namespace.as_deref() == Some(self.grammar)
    }

    /// What is kept and not offered: another namespace's element, and a callback.
    fn note(&mut self, element: &UiElement, path: &[u32]) {
        if !self.ours(element) {
            self.diagnostics.push(format!("{}: the element {} of {} is kept and not read", place(path), element.local, element.namespace.as_deref().unwrap_or("no namespace")));
        }
        for (attribute, _) in element.attributes().filter(|(attribute, _)| is_callback_attribute(attribute)) {
            self.diagnostics.push(format!("{}: {} names a callback; it is kept and not run", place(path), attribute));
        }
    }

    /// The elements of the ribbon grammar among an element's children, each with what is in it.
    fn items(&mut self, parent: &UiElement, path: &[u32]) -> Vec<UiItem> {
        let mut items = Vec::new();
        for (at, child) in parent.children().enumerate() {
            let mut path = path.to_vec();
            path.push(at as u32);
            self.note(child, &path);
            if !self.ours(child) {
                continue;
            }
            let children = self.items(child, &path);
            items.push(UiItem {
                path,
                element: child.local.clone(),
                id: child.id().map(name),
                at: child.place().map(|place| match place {
                    UiPlace::Before(id) => UiAnchor::Before(name(id)),
                    UiPlace::After(id) => UiAnchor::After(name(id)),
                }),
                visible: child.visible(),
                label: child.attribute("label").map(str::to_owned),
                keytip: child.attribute("keytip").map(str::to_owned),
                image: child.attribute("imageMso").map(str::to_owned),
                children,
            });
        }
        items
    }
}

fn boolean(element: &UiElement, attribute: &str) -> bool {
    matches!(element.attribute(attribute), Some("true" | "1"))
}

fn said(file: &OfficeUi, revision: String) -> UiCustomization {
    let mut reading = Reading { grammar: file.grammar(), diagnostics: Vec::new() };
    let mut said = UiCustomization { revision, ..UiCustomization::default() };
    let root = file.root();
    reading.note(root, &[]);
    for (at, part) in root.children().enumerate() {
        let path = [at as u32];
        reading.note(part, &path);
        if part.kind != Some(RibbonKind::Ribbon) {
            if reading.ours(part) {
                reading.diagnostics.push(format!("{}: {} is kept and not read", place(&path), part.local));
            }
            continue;
        }
        said.from_scratch |= boolean(part, "startFromScratch");
        for (at, section) in part.children().enumerate() {
            let path = [path[0], at as u32];
            reading.note(section, &path);
            match section.kind {
                Some(RibbonKind::Tabs) => said.tabs.extend(reading.items(section, &path)),
                Some(RibbonKind::QuickAccessToolbar) => {
                    let toolbar = said.toolbar.get_or_insert_with(UiToolbar::default);
                    for (at, controls) in section.children().enumerate() {
                        let path = [path[0], path[1], at as u32];
                        reading.note(controls, &path);
                        match controls.kind {
                            Some(RibbonKind::SharedControls) => toolbar.shared.extend(reading.items(controls, &path)),
                            Some(RibbonKind::DocumentControls) => toolbar.document.extend(reading.items(controls, &path)),
                            _ if reading.ours(controls) => reading.diagnostics.push(format!("{}: {} is kept and not read", place(&path), controls.local)),
                            _ => {}
                        }
                    }
                }
                Some(RibbonKind::ContextualTabs) => {
                    for (at, set) in section.children().enumerate() {
                        let path = [path[0], path[1], at as u32];
                        reading.note(set, &path);
                        match (set.kind, set.id()) {
                            (Some(RibbonKind::TabSet), Some(UiId::BuiltIn(id))) => said.contextual.entry(id.clone()).or_default().extend(reading.items(set, &path)),
                            _ if reading.ours(set) => reading.diagnostics.push(format!("{}: {} is not a tab set of Office's and is kept and not read", place(&path), set.local)),
                            _ => {}
                        }
                    }
                }
                _ if reading.ours(section) => reading.diagnostics.push(format!("{}: {} is kept and not read", place(&path), section.local)),
                _ => {}
            }
        }
    }
    said.diagnostics = reading.diagnostics;
    said
}

/// Reads a settings file. A refusal keeps nothing.
pub(crate) fn read(bytes: &[u8]) -> Result<(Kept, UiCustomization), Refusal> {
    let file = OfficeUi::parse(bytes).map_err(|why| refused(format!("The settings file is refused: {why}")))?;
    let revision = revision(bytes);
    let said = said(&file, revision.clone());
    Ok((Kept { revision, file }, said))
}

fn at(path: &[u32]) -> Vec<usize> {
    path.iter().map(|at| *at as usize).collect()
}

/// The kept file with the edits applied in order, each path being of the file as the edits before it left
/// it: the new kept file and its bytes. One refused edit refuses them all. An export is written with the
/// command element Excel puts before the document element, and the settings file without it, whichever of
/// the two was read.
pub(crate) fn write(kept: &Kept, base: &str, edits: &[UiEdit], format: CustomizationFormat) -> Result<(Kept, Vec<u8>), Refusal> {
    if kept.revision != base {
        return Err(refused(format!("The settings file kept is revision {}, not {base}", kept.revision)));
    }
    let mut file = kept.file.clone();
    let no_callback = |attribute: &str| {
        if is_callback_attribute(attribute) { Err(format!("{attribute} names a callback and cannot be set")) } else { Ok(()) }
    };
    for (index, edit) in edits.iter().enumerate() {
        let done = match edit {
            UiEdit::Set { path, attribute, value } => no_callback(attribute).and_then(|()| file.set_attribute(&at(path), attribute, value.as_deref())),
            UiEdit::Insert { parent, index, element, attributes } => attributes.iter().try_for_each(|(attribute, _)| no_callback(attribute)).and_then(|()| {
                let attributes: Vec<(&str, &str)> = attributes.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
                file.insert(&at(parent), *index as usize, element, &attributes).map(drop)
            }),
            UiEdit::Remove { path } => file.remove(&at(path)),
        };
        done.map_err(|why| refused(format!("Edit {} of the settings file is refused: {why}", index + 1)))?;
    }
    let bytes = file.to_bytes_as(format == CustomizationFormat::ExportedUi);
    // What is given out must read again; the file read back is the one kept.
    let file = OfficeUi::parse(&bytes).map_err(|why| refused(format!("The edited settings file would not read again: {why}")))?;
    Ok((Kept { revision: revision(&bytes), file }, bytes))
}
