//! `VBComponent.Designer`, the controls on it and the `Properties` of a UserForm (dc-oxh8w.41): what macros and add-ins
//! change of a form without showing it. The objects are of the library MSForms. The form is CalcForms' reading of the
//! design in the workbook's `vbaProject.bin`, the one the Forms Designer edits, and each change is written back at once.
use super::macro_code::{given, number_of, place, text_of, OpenCode, CODE};
use super::*;
use calc_object_model::descriptor::TypeRef;
use calc_object_model::{CodePlace, Handler, Member};
use calcforms_formfile::{ControlKind, Folder, FormFile, Node, Tab};
use serde_json::{json, Value};

/// What `VBComponent.Properties` of a UserForm lists.
pub(super) const FORM_PROPERTIES: &str = "\
    ActiveControl BackColor BorderColor BorderStyle CanPaste CanRedo CanUndo Controls Cycle _Font_Reserved Font ForeColor \
    InsideHeight InsideWidth KeepScrollBarsVisible MouseIcon MousePointer PictureAlignment Picture PictureSizeMode \
    PictureTiling ScrollBars ScrollHeight ScrollLeft ScrollTop ScrollWidth Selected SpecialEffect VerticalScrollBarSide Zoom \
    DesignMode ShowToolbox ShowGridDots SnapToGrid GridX GridY DrawBuffer Name Caption Left Top Width Height Enabled Tag \
    HelpContextID WhatsThisButton WhatsThisHelp RightToLeft StartUpPosition ShowModal";

/// Properties that a control or form has in its design under the same name.
const DESIGNED: [&str; 86] = [
    "Accelerator", "Alignment", "AutoSize", "AutoTab", "AutoWordSelect", "BackColor", "BackStyle", "BorderColor", "BorderStyle",
    "BoundColumn", "Cancel", "Caption", "ColumnCount", "ColumnHeads", "ColumnWidths", "ControlSource", "ControlTipText", "Cycle",
    "Default", "Delay", "DragBehavior", "DrawBuffer", "DropButtonStyle", "Enabled", "EnterFieldBehavior", "EnterKeyBehavior",
    "ForeColor", "GroupName", "Height", "HelpContextID", "HideSelection", "IMEMode", "IntegralHeight", "KeepScrollBarsVisible",
    "LargeChange", "Left", "ListRows", "ListStyle", "ListWidth", "Locked", "MatchEntry", "MatchRequired", "Max", "MaxLength", "Min",
    "MousePointer", "MultiLine", "MultiRow", "MultiSelect", "Name", "Orientation", "PasswordChar", "PictureAlignment",
    "PicturePosition", "PictureSizeMode", "PictureTiling", "ProportionalThumb", "RowSource", "ScrollBars", "ScrollHeight",
    "ScrollLeft", "ScrollTop", "ScrollWidth", "SelectionMargin", "ShowDropButtonWhen", "SmallChange", "SpecialEffect", "Style",
    "TabIndex", "TabKeyBehavior", "TabStop", "Tag", "TextAlign", "Top",
    "TabFixedHeight", "TabFixedWidth", "TabOrientation", "TakeFocusOnClick", "TextColumn", "TripleState", "Value",
    "VerticalScrollBarSide", "Visible", "Width", "WordWrap", "Zoom",
];
/// Properties that no design has, with what they are while the form is only designed.
const OF_ITS_OWN: [&str; 32] = [
    "ActiveControl", "BoundValue", "CanPaste", "CanRedo", "CanUndo", "Controls", "DesignMode", "Font", "FontBold", "FontItalic",
    "FontName", "FontSize", "FontStrikethru", "FontUnderline", "FontWeight", "InSelection", "Index", "InsideHeight", "InsideWidth",
    "LayoutEffect", "ListCount", "ListIndex", "MouseIcon", "Object", "Pages", "Parent", "Picture", "SelectedItem", "Tabs", "Text",
    "TextLength", "TransitionEffect",
];

/// The control classes that a program identifier names, `Forms.CommandButton.1`.
const KINDS: [&str; 14] = [
    "CheckBox", "ComboBox", "CommandButton", "Frame", "Image", "Label", "ListBox", "MultiPage", "OptionButton", "ScrollBar",
    "SpinButton", "TabStrip", "TextBox", "ToggleButton",
];

fn wrong(property: &str) -> AutoError {
    AutoError::excel(380, format!("Could not set the {property} property. Invalid property value."))
}

fn bad_call() -> AutoError {
    AutoError::excel(5, "Invalid procedure call or argument")
}

fn no_member() -> AutoError {
    AutoError::excel(438, "Object doesn't support this property or method")
}

/// For the name of a control that is no name of VBA, or that another control has.
fn bad_name(name: &str) -> AutoError {
    if super::module_text::valid_name(name) {
        AutoError::excel(440, "Automation error")
    } else {
        AutoError::excel(40044, "Application-defined or object-defined error")
    }
}

/// Whether a control of `kind` has a member that `IControl` lists for all of them.
fn has(kind: ControlKind, member: &str) -> bool {
    match (kind.class_name(), member) {
        (kind, "Cancel" | "Default") => kind == "CommandButton",
        (kind, "RowSource") => matches!(kind, "ComboBox" | "ListBox"),
        ("Label" | "Frame" | "CommandButton" | "TabStrip" | "MultiPage" | "Image", "ControlSource") => false,
        ("Image", "TabIndex" | "TabStop" | "HelpContextID" | "BoundValue") => false,
        _ => true,
    }
}

fn broken(why: String) -> AutoError {
    AutoError::not_modelled(format!("The form: {why}"), CODE)
}

fn node(folder: &Folder, id: u32) -> Option<&Node> {
    let own = folder.children.iter().find(|node| node.id() == id);
    own.or_else(|| folder.children.iter().find_map(|own| node(own.nested.as_deref()?, id)))
}

/// The control, or the page, that holds `id`. `None` for one on the form itself.
fn holder(folder: &Folder, id: u32) -> Option<&Node> {
    folder.children.iter().find_map(|own| {
        let nested = own.nested.as_deref()?;
        if nested.children.iter().any(|node| node.id() == id) { Some(own) } else { holder(nested, id) }
    })
}

/// The controls in a container and in what it contains. Pages and a MultiPage's own tab strip are none.
fn controls(folder: &Folder) -> Vec<&Node> {
    let mut found = Vec::new();
    for node in &folder.children {
        if node.class() != 7 && !node.name().is_empty() {
            found.push(node);
        }
        found.extend(node.nested.as_deref().map(controls).unwrap_or_default());
    }
    // In the order in which they were made, wherever they lie.
    found.sort_by_key(|node| node.id());
    found
}

fn class(node: &Node) -> &'static str {
    match node.kind() {
        Some(kind) => kind.class_name(),
        None if node.class() == 7 => "Page",
        None => "Control",
    }
}

fn of_forms(class: &str, workbook: u64, place: CodePlace) -> AutoValue {
    let id = Descriptor::get().id_in("MSForms", class).expect("a type of MSForms");
    AutoValue::Object(ObjectRef::new(
        Descriptor::get().default_interface(id),
        ObjectKey::BookPart { workbook, part: calc_object_model::BookPart::Code(place) },
    ))
}

pub(super) fn designer_of(workbook: u64, module: u32) -> AutoValue {
    of_forms("UserForm", workbook, CodePlace::Design(module))
}

fn control_object(workbook: u64, module: u32, node: &Node) -> AutoValue {
    of_forms(class(node), workbook, CodePlace::Control(module, node.id()))
}

/// Members that every control has from the form it stands on, `IControl`, which the type library lists apart. A form has its
/// name in this way.
pub(super) fn extender_members(target: &ObjectRef) -> &'static [Member] {
    let ObjectKey::BookPart { part: calc_object_model::BookPart::Code(place), .. } = &target.key else { return &[] };
    let descriptor = Descriptor::get();
    let members: &'static [Member] = descriptor.id_in("MSForms", "IControl").map_or(&[], |id| &descriptor.ty(id).members);
    match place {
        CodePlace::Control(..) => members,
        CodePlace::Design(_) => {
            let name = members.iter().position(|member| member.name == "Name" && member.invoke == InvokeKind::Get);
            name.map_or(&[], |at| &members[at..=at])
        }
        _ => &[],
    }
}

/// The same call on `IControl` where the control's own class has no such member.
pub(super) fn as_extender<'a>(target: &ObjectRef, call: &Call<'a>) -> Option<Call<'a>> {
    let own = extender_members(target).iter().any(|member| std::ptr::eq(member, call.member));
    let interface = Descriptor::get().id_in("MSForms", "IControl")?;
    (own && interface != call.interface).then(|| Call { interface, member: call.member, args: call.args.clone(), lcid: call.lcid })
}

/// A length as macros read it: a design holds hundredths of a millimetre, and 60 points shall not come back as 60.00945.
fn twips(points: f64) -> f64 {
    (points * 20.0).round() / 20.0
}

/// `50 pt;60.01 pt`, the widths of columns, in the same way.
fn widths(text: &str) -> String {
    let width = |part: &str| Some(format!("{} pt", twips(part.trim().strip_suffix("pt")?.trim().parse().ok()?)));
    text.split(';').map(|part| width(part).unwrap_or_else(|| part.to_owned())).collect::<Vec<_>>().join(";")
}

/// A property as the type library declares it.
fn typed(value: &Value, member: &Member) -> AutoValue {
    match value {
        Value::Bool(value) => AutoValue::Bool(*value),
        Value::String(text) => AutoValue::text(text),
        Value::Number(number) => {
            let real = number.as_f64().unwrap_or_default();
            match TypeRef::parse(&member.ret).underlying() {
                TypeRef::Base(name) if name == "R4" => AutoValue::R4(twips(real) as f32),
                TypeRef::Base(name) if name == "R8" => AutoValue::R8(real),
                TypeRef::Base(name) if name == "I2" => AutoValue::I2(real as i16),
                // A color of the system has its highest bit set.
                _ => AutoValue::I4(number.as_i64().unwrap_or(real as i64) as i32),
            }
        }
        _ => AutoValue::Empty,
    }
}

/// A value for a property that is now like `now`.
fn entered(property: &str, value: &AutoValue, now: &Value) -> Result<Value, AutoError> {
    let real = |value: &AutoValue| match value {
        AutoValue::R4(value) => Ok(f64::from(*value)),
        AutoValue::R8(value) => Ok(*value),
        AutoValue::Text(text) => text.to_string_lossy().trim().parse::<f64>().map_err(|_| geometry::type_mismatch()),
        other => geometry::integer(other).map(|value| value as f64),
    };
    Ok(match now {
        Value::Bool(_) => json!(geometry::boolean(value)?),
        Value::String(_) if matches!(value, AutoValue::Null) => json!(""),
        Value::String(_) => json!(value.as_text().ok_or_else(geometry::type_mismatch)?),
        Value::Number(_) if matches!(
            property,
            "Left" | "Top" | "Width" | "Height" | "ScrollLeft" | "ScrollTop" | "ScrollWidth" | "ScrollHeight" | "ListWidth"
                | "TabFixedWidth" | "TabFixedHeight"
        ) => json!(real(value)?),
        _ => json!(geometry::integer(value)?),
    })
}

/// A font as the design has it: size, effects, weight and name.
#[derive(Clone)]
struct FontText {
    size: f64,
    effects: u32,
    name: String,
}
impl FontText {
    fn read(text: &Value) -> Option<FontText> {
        let mut parts = text.as_str()?.splitn(4, ' ');
        let (size, effects, _) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?);
        Some(FontText { size, effects, name: parts.next()?.to_owned() })
    }
    fn write(&self) -> Value {
        json!(format!("{} {} {} {}", self.size, self.effects, if self.effects & 1 != 0 { 700 } else { 400 }, self.name))
    }
    /// The number of an effect's bit.
    fn effect(member: &str) -> Option<u32> {
        Some(match member.trim_start_matches("Font") {
            "Bold" => 0,
            "Italic" => 1,
            "Underline" => 2,
            "Strikethrough" | "Strikethru" => 3,
            _ => return None,
        })
    }
    fn get(&self, member: &str) -> Option<AutoValue> {
        if let Some(bit) = FontText::effect(member) {
            return Some(AutoValue::Bool(self.effects >> bit & 1 != 0));
        }
        Some(match member.trim_start_matches("Font") {
            "Name" => AutoValue::text(&self.name),
            "Size" => AutoValue::Currency((self.size * 10_000.0).round() as i64),
            "Charset" => AutoValue::I2(1),
            "Weight" => AutoValue::I2(if self.effects & 1 != 0 { 700 } else { 400 }),
            _ => return None,
        })
    }
    fn set(&mut self, member: &str, value: &AutoValue) -> Result<(), AutoError> {
        if let Some(bit) = FontText::effect(member) {
            let on = geometry::boolean(value)?;
            self.effects = self.effects & !(1 << bit) | u32::from(on) << bit;
            return Ok(());
        }
        match member.trim_start_matches("Font") {
            "Name" => self.name = value.as_text().ok_or_else(geometry::type_mismatch)?,
            "Size" => {
                let Value::Number(size) = entered("Width", value, &json!(0))? else { return Err(geometry::type_mismatch()) };
                self.size = size.as_f64().filter(|size| (0.5..=1638.0).contains(size)).ok_or_else(|| wrong("Size"))?;
            }
            // The letters of the Western character set, which is all that a design here has.
            "Charset" if matches!(geometry::integer(value)?, 0 | 1) => {}
            "Weight" => self.effects = self.effects & !1 | u32::from(geometry::integer(value)? > 550),
            other => return Err(AutoError::not_modelled(format!("Font.{other} of a form's design"), CODE)),
        }
        Ok(())
    }
}

fn plain(name: &str) -> Option<AutoValue> {
    Some(match name {
        "ActiveControl" | "MouseIcon" => AutoValue::Empty,
        "CanPaste" | "CanRedo" | "CanUndo" | "InSelection" => AutoValue::Bool(false),
        // As the form's own state says.
        "DesignMode" => AutoValue::I4(-2),
        "ListCount" | "MultiSelect" | "TransitionEffect" => AutoValue::I4(0),
        // Of a ListBox, whose design has no room for it.
        "TextAlign" => AutoValue::I4(2),
        "ListIndex" => AutoValue::I4(-1),
        _ => return None,
    })
}

impl OpenCode {
    /// What `read` finds in the design of a form.
    fn drawn<T>(&self, module: u32, read: impl FnOnce(&FormFile) -> Result<T, AutoError>) -> Result<T, AutoError> {
        read(&*self.design(module)?)
    }

    fn command(&mut self, module: u32, failed: impl FnOnce(String) -> AutoError, command: &Value) -> Result<(), AutoError> {
        let mut file = (*self.design(module)?).clone();
        calcforms_designer::apply(&mut file, command).map_err(failed)?;
        self.keep_design(module, file)
    }
}

/// A place on a design: the form itself (`None`) or a control.
fn spot(target: &ObjectRef) -> Result<(u64, u32, Option<u32>), AutoError> {
    let (workbook, place) = place(target)?;
    Ok(match place {
        CodePlace::Design(module) => (workbook, *module, None),
        CodePlace::Control(module, id) => (workbook, *module, Some(*id)),
        CodePlace::Controls(module, id) | CodePlace::DesignFont(module, id) => (workbook, *module, *id),
        CodePlace::Tabs(module, id) | CodePlace::Tab(module, id, _) => (workbook, *module, Some(*id)),
        _ => return Err(geometry::type_mismatch()),
    })
}

/// Where the window's inside begins in a form's file, in twentieths of a point, for a form at the corner of the screen.
const CORNER: [(&str, &str, f64); 2] = [("Left", "ClientLeft", 120.0), ("Top", "ClientTop", 465.0)];

fn place_on_screen(file: &FormFile, name: &str) -> f64 {
    let (_, key, corner) = CORNER[usize::from(name == "Top")];
    file.header.get(key).and_then(|at| at.trim().parse::<f64>().ok()).map_or(0.0, |at| (at - corner) / 20.0)
}

fn drawn_node(file: &FormFile, id: u32) -> Result<&Node, AutoError> {
    node(&file.root, id).ok_or(AutoError::Disconnected)
}

fn name_of(file: &FormFile, id: Option<u32>) -> Result<String, AutoError> {
    Ok(match id {
        Some(id) => drawn_node(file, id)?.name(),
        None => file.header.name.clone(),
    })
}

fn described(file: &FormFile, id: Option<u32>) -> Result<Value, AutoError> {
    match id {
        Some(id) => calcforms_designer::control(drawn_node(file, id)?),
        None => calcforms_designer::form(file),
    }
    .map_err(broken)
}

/// The number of a page among its MultiPage's.
fn page_number(file: &FormFile, page: &Node) -> Result<(String, usize), AutoError> {
    let own = holder(&file.root, page.id()).ok_or(AutoError::Disconnected)?;
    let names = own.tab_items().map_err(broken)?;
    let at = names.iter().position(|(name, _)| *name == page.name()).ok_or(AutoError::Disconnected)?;
    Ok((own.name(), at))
}

/// The same for one that is to be removed.
fn removed(which: &AutoValue, names: &[String]) -> Result<usize, AutoError> {
    chosen(which, names).map_err(|error| if matches!(which, AutoValue::Text(_)) { geometry::type_mismatch() } else { error })
}

/// The command that gives a page or a tab another place among its neighbours.
fn moved_tab(own: &str, at: usize, to: &AutoValue) -> Result<Value, AutoError> {
    let to = u32::try_from(geometry::integer(to)?).map_err(|_| wrong("Index"))?;
    Ok(json!({"op": "move_page", "name": own, "index": at, "to": to}))
}

fn tab_value(tab: &Tab, member: &str) -> Option<AutoValue> {
    Some(match member {
        "Name" => AutoValue::text(&tab.name),
        "Caption" => AutoValue::text(&tab.caption),
        "ControlTipText" => AutoValue::text(&tab.tip),
        "Tag" => AutoValue::text(&tab.tag),
        "Accelerator" => AutoValue::text(&tab.accelerator),
        "Visible" => AutoValue::Bool(tab.visible),
        "Enabled" => AutoValue::Bool(tab.enabled),
        _ => return None,
    })
}

/// The item that a number counted from 0, or a name, asks for.
fn chosen(which: &AutoValue, names: &[String]) -> Result<usize, AutoError> {
    match which {
        AutoValue::Text(name) => {
            let name = name.to_string_lossy();
            names.iter().position(|own| own.eq_ignore_ascii_case(&name)).ok_or_else(bad_call)
        }
        which => usize::try_from(geometry::integer(which)?).ok().filter(|at| *at < names.len()).ok_or_else(bad_call),
    }
}

impl WorkbookAutomation {
    fn design_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (workbook, module, id) = spot(target)?;
        let name = call.member.name.as_str();
        self.seen(target, |code| code.drawn(module, |file| {
            let own = id.map(|id| drawn_node(file, id)).transpose()?;
            let page = own.filter(|own| own.class() == 7);
            // What the strip of a MultiPage has of a page.
            if let Some(page) = page && matches!(name, "Caption" | "ControlTipText" | "Accelerator" | "Visible" | "Enabled" | "Index") {
                let (_, at) = page_number(file, page)?;
                let tabs = holder(&file.root, page.id()).ok_or(AutoError::Disconnected)?.tabs().map_err(broken)?;
                return Ok(match name {
                    "Index" => AutoValue::I4(at as i32),
                    name => tabs.get(at).and_then(|tab| tab_value(tab, name)).ok_or(AutoError::Disconnected)?,
                });
            }
            let look = described(file, id)?;
            let kind = own.and_then(Node::kind);
            let checks = kind.is_some_and(ControlKind::is_check);
            if kind.is_some_and(|kind| !has(kind, name)) {
                return Err(no_member());
            }
            match name {
                "LayoutEffect" => return Err(AutoError::excel(440, "Automation error")),
                "Alignment" | "GroupName" | "SpecialEffect" if kind == Some(ControlKind::ToggleButton) => {
                    return Err(AutoError::excel(394, "Get not supported (write-only property)"));
                }
                "ListWidth" => return Ok(AutoValue::text(&format!("{} pt", twips(look[name].as_f64().unwrap_or_default())))),
                "BoundValue" if kind == Some(ControlKind::Label) => return Ok(AutoValue::text(look["Caption"].as_str().unwrap_or_default())),
                "ColumnWidths" => return Ok(AutoValue::text(&widths(look[name].as_str().unwrap_or_default()))),
                "Text" => return Ok(AutoValue::text(look["Value"].as_str().unwrap_or_default())),
                "Value" | "BoundValue" if checks => {
                    return Ok(match look["Value"].as_str().unwrap_or_default() {
                        "" | "2" => AutoValue::Null,
                        value => AutoValue::Bool(value != "0" && !value.eq_ignore_ascii_case("False")),
                    });
                }
                "Value" | "BoundValue" if kind == Some(ControlKind::ListBox) && look["Value"] == "" => return Ok(AutoValue::Null),
                "Value" | "BoundValue" if kind == Some(ControlKind::CommandButton) => return Ok(AutoValue::Bool(false)),
                "BoundValue" => return Ok(typed(&look["Value"], call.member)),
                "TextLength" => return Ok(AutoValue::I4(look["Value"].as_str().unwrap_or_default().encode_utf16().count() as i32)),
                "Controls" => return Ok(of_forms("Controls", workbook, CodePlace::Controls(module, id))),
                "Pages" | "Tabs" => return Ok(of_forms(name, workbook, CodePlace::Tabs(module, id.ok_or(AutoError::Disconnected)?))),
                "SelectedItem" => {
                    let own = own.ok_or(AutoError::Disconnected)?;
                    let at = look["Value"].as_i64().and_then(|at| usize::try_from(at).ok());
                    let Some(at) = at else { return Ok(AutoValue::Empty) };
                    return Self::tab_object(workbook, module, own, at);
                }
                "Object" => return Ok(AutoValue::Object(target.clone())),
                "Parent" => {
                    return Ok(match holder(&file.root, id.ok_or(AutoError::Disconnected)?) {
                        Some(own) => control_object(workbook, module, own),
                        None => designer_of(workbook, module),
                    });
                }
                "Font" if look.get("Font").is_some() => {
                    let class = if own.is_none_or(|own| own.class() == 14) { "Font" } else { "IFont" };
                    return Ok(of_forms(class, workbook, CodePlace::DesignFont(module, id)));
                }
                name if name.starts_with("Font") => {
                    if let Some(value) = FontText::read(&look["Font"]).and_then(|font| font.get(name)) {
                        return Ok(value);
                    }
                }
                "Picture" if look.get("Picture").is_none_or(|own| own == "") => return Ok(AutoValue::Empty),
                "Left" | "Top" if id.is_none() => return Ok(AutoValue::R4(place_on_screen(file, name) as f32)),
                "InsideWidth" | "InsideHeight" if own.is_some() => {
                    let nested = own.and_then(|own| own.nested.as_deref()).ok_or(AutoError::Disconnected)?;
                    let (width, height) = nested.form.record.size(10).map_err(broken)?;
                    // The edge of a frame that is sunken, raised or the like.
                    let edge = if look["SpecialEffect"].as_i64().is_some_and(|effect| effect != 0) { 3.0 } else { 0.0 };
                    return Ok(AutoValue::R4(twips(if name == "InsideWidth" { width } else { height } - edge) as f32));
                }
                "InsideWidth" | "InsideHeight" if id.is_none() => {
                    let (width, height) = file.root.form.record.size(10).map_err(broken)?;
                    return Ok(AutoValue::R4(if name == "InsideWidth" { twips(width) } else { twips(height) } as f32));
                }
                _ => {}
            }
            if let Some(value) = look.get(name).filter(|_| name != "Picture") {
                return Ok(typed(value, call.member));
            }
            if let Some(value) = plain(name) {
                return Ok(value);
            }
            // Every control has the members of `IControl`, also where they say nothing of its kind.
            if id.is_some() && Descriptor::get().id_in("MSForms", "IControl") == Some(call.interface) {
                return Ok(match TypeRef::parse(&call.member.ret).underlying() {
                    TypeRef::Base(kind) if kind == "BSTR" => AutoValue::text(""),
                    TypeRef::Base(kind) if kind == "BOOL" => AutoValue::Bool(false),
                    TypeRef::Base(kind) if kind == "VARIANT" => AutoValue::Empty,
                    _ => AutoValue::I4(0),
                });
            }
            Err(AutoError::not_modelled(format!("{} of a form's design", call.label()), CODE))
        }))
    }

    fn design_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let member = call.member.name.as_str();
        let value = call.arg(0);
        self.put_drawn(target, member, value)
    }

    fn put_drawn(&self, target: &ObjectRef, member: &str, value: &AutoValue) -> Reply {
        let (_, module, id) = spot(target)?;
        self.change(target, |code| {
            let (name, look, kind, page) = code.drawn(module, |file| {
                let own = id.map(|id| drawn_node(file, id)).transpose()?;
                let page = own.filter(|own| own.class() == 7).map(|own| page_number(file, own)).transpose()?;
                Ok((name_of(file, id)?, described(file, id)?, own.and_then(Node::kind), page))
            })?;
            if let Some((own, at)) = &page && matches!(member, "Caption" | "ControlTipText" | "Accelerator" | "Visible" | "Enabled") {
                let now = if matches!(member, "Visible" | "Enabled") { json!(true) } else { json!("") };
                let value = entered(member, value, &now)?;
                return code.command(module, |_| wrong(member), &json!({"op": "set_page", "name": own, "index": at, "property": member, "value": value}));
            }
            if let Some((own, at)) = &page && member == "Index" {
                return code.command(module, |_| wrong(member), &moved_tab(own, *at, value)?);
            }
            if member == "Name" {
                let new = value.as_text().ok_or_else(geometry::type_mismatch)?;
                if new.eq_ignore_ascii_case(&name) && id.is_some() {
                    return Ok(());
                }
                if id.is_none() {
                    let at = code.at(module)?;
                    return code.rename(at, &new);
                }
                return code.command(module, |_| bad_name(&new), &json!({"op": "rename", "name": name, "new": new}));
            }
            if let Some((_, key, corner)) = CORNER.iter().find(|(own, ..)| id.is_none() && *own == member) {
                let at = entered(member, value, &json!(0))?.as_f64().ok_or_else(|| wrong(member))?;
                let mut file = (*code.design(module)?).clone();
                file.header.set(key, &format!("{}", (at * 20.0 + corner).round())).map_err(broken)?;
                return code.keep_design(module, file);
            }
            let property = if matches!(member, "Text" | "BoundValue") { "Value" } else { member };
            if let Some(effect) = property.strip_prefix("Font").filter(|rest| !rest.is_empty()) {
                let mut font = FontText::read(&look["Font"]).ok_or_else(|| wrong(member))?;
                font.set(effect, value)?;
                return code.command(module, |_| wrong(member), &json!({"op": "set", "name": name, "property": "Font", "value": font.write()}));
            }
            if matches!(property, "Picture" | "MouseIcon") {
                // `Nothing` takes a picture away.
                if !matches!(value, AutoValue::Empty) {
                    return Err(AutoError::not_modelled(format!("{property} from a picture, on a form's design"), CODE));
                }
                if property == "MouseIcon" || look.get("Picture").is_none_or(|own| own == "") {
                    return Ok(());
                }
                return code.command(module, |_| wrong(member), &json!({"op": "set", "name": name, "property": "Picture", "value": ""}));
            }
            let now = look.get(property).ok_or_else(|| AutoError::not_modelled(format!("{member} of a form's design"), CODE))?;
            let given = if property == "Value" && kind.is_some_and(ControlKind::is_check) {
                // Neither, for what is no answer to a yes or no.
                json!(match value {
                    AutoValue::Bool(on) => i32::from(*on).to_string(),
                    value => match geometry::integer(value) {
                        Ok(value @ (0 | 1)) => value.to_string(),
                        Ok(-1) => "1".to_owned(),
                        _ => String::new(),
                    },
                })
            } else {
                entered(property, value, now)?
            };
            let number = given.as_i64();
            let given = match (property, number) {
                ("MousePointer", Some(number)) if !(0..=15).contains(&number) && number != 99 => return Err(wrong(member)),
                ("SpecialEffect", Some(number)) if !matches!(number, 0..=3 | 6) => return Err(wrong(member)),
                ("Value", Some(number)) if matches!(kind, Some(ControlKind::ScrollBar | ControlKind::SpinButton)) => {
                    let [min, max] = ["Min", "Max"].map(|end| look[end].as_i64().unwrap_or_default());
                    if !(min.min(max)..=max.max(min)).contains(&number) {
                        return Err(wrong(member));
                    }
                    given
                }
                ("Value", Some(number)) if matches!(kind, Some(ControlKind::MultiPage | ControlKind::TabStrip)) => {
                    let count = code.drawn(module, |file| drawn_node(file, id.ok_or(AutoError::Disconnected)?)?.tab_items().map_err(broken))?.len();
                    if !(-1..count as i64).contains(&number) {
                        return Err(wrong(member));
                    }
                    given
                }
                // The last place at most.
                ("TabIndex", Some(number)) => {
                    let count = code.drawn(module, |file| {
                        let own = id.and_then(|id| holder(&file.root, id)).and_then(|own| own.nested.as_deref()).unwrap_or(&file.root);
                        Ok(own.children.len() as i64)
                    })?;
                    json!(number.min(count - 1))
                }
                _ => given,
            };
            let command = match property {
                "Left" | "Top" => json!({"op": "move", "name": name, (property.to_lowercase()): given}),
                "Width" | "Height" => json!({"op": "resize", "name": name, (property.to_lowercase()): given}),
                _ => json!({"op": "set", "name": name, "property": property, "value": given}),
            };
            let failed = |_| if member == "ColumnWidths" { geometry::type_mismatch() } else { wrong(member) };
            code.command(module, failed, &command)
        })?;
        Ok(AutoValue::Empty)
    }

    fn design_font(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        let font = self.seen(target, |code| code.drawn(module, |file| {
            FontText::read(&described(file, id)?["Font"]).ok_or(AutoError::Disconnected)
        }))?;
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            return font.get(&call.member.name).ok_or_else(|| AutoError::not_modelled(call.label(), CODE));
        }
        let mut font = font;
        font.set(&call.member.name, call.arg(0))?;
        self.change(target, |code| {
            let name = code.drawn(module, |file| name_of(file, id))?;
            code.command(module, |_| wrong(&call.member.name), &json!({"op": "set", "name": name, "property": "Font", "value": font.write()}))
        })?;
        Ok(AutoValue::Empty)
    }

    /// Another object's font, or one that a macro made.
    fn set_design_font(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let AutoValue::Object(font) = call.arg(0) else { return Err(geometry::type_mismatch()) };
        let (_, module, id) = spot(target)?;
        let (_, from, own) = spot(font)?;
        let text = self.seen(font, |code| code.drawn(from, |file| Ok(described(file, own)?["Font"].clone())))?;
        self.change(target, |code| {
            let name = code.drawn(module, |file| name_of(file, id))?;
            code.command(module, |_| wrong("Font"), &json!({"op": "set", "name": name, "property": "Font", "value": text}))
        })?;
        Ok(AutoValue::Empty)
    }

    fn move_control(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        self.change(target, |code| {
            let name = code.drawn(module, |file| name_of(file, id))?;
            for (op, places) in [("move", [("left", 0), ("top", 1)]), ("resize", [("width", 2), ("height", 3)])] {
                let mut command = json!({"op": op, "name": name});
                let mut any = false;
                for (key, at) in places {
                    if let Some(value) = given(call, at) {
                        command[key] = entered("Left", value, &json!(0))?;
                        any = true;
                    }
                }
                if any {
                    code.command(module, |_| bad_call(), &command)?;
                }
            }
            Ok(AutoValue::Empty)
        })
    }

    fn order_control(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        let direction = match given(call, 0).map_or(Ok(0), geometry::integer)? {
            0 => "front",
            1 => "back",
            _ => return Err(bad_call()),
        };
        self.change(target, |code| {
            let name = code.drawn(module, |file| name_of(file, id))?;
            code.command(module, broken, &json!({"op": "order", "name": name, "direction": direction}))?;
            Ok(AutoValue::Empty)
        })
    }

    /// The controls of a `Controls`: their numbers and names.
    fn design_controls(&self, target: &ObjectRef) -> Result<Vec<(u32, String)>, AutoError> {
        let (_, module, id) = spot(target)?;
        self.seen(target, |code| code.drawn(module, |file| {
            let folder = match id {
                Some(id) => drawn_node(file, id)?.nested.as_deref().ok_or(AutoError::Disconnected)?,
                None => &file.root,
            };
            Ok(controls(folder).iter().map(|node| (node.id(), node.name())).collect())
        }))
    }

    fn picked_control(&self, target: &ObjectRef, which: &AutoValue) -> Result<u32, AutoError> {
        let listed = self.design_controls(target)?;
        let names: Vec<_> = listed.iter().map(|(_, name)| name.clone()).collect();
        Ok(listed[chosen(which, &names)?].0)
    }

    fn control_at(&self, target: &ObjectRef, id: u32) -> Reply {
        let (workbook, module, _) = spot(target)?;
        self.seen(target, |code| code.drawn(module, |file| Ok(control_object(workbook, module, drawn_node(file, id)?))))
    }

    fn add_design_control(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        let program = text_of(call, 0)?;
        let class = program.get(..6).filter(|start| start.eq_ignore_ascii_case("Forms.")).and_then(|_| program[6..].split('.').next());
        let kind = KINDS.iter().find(|kind| class.is_some_and(|class| class.eq_ignore_ascii_case(kind)));
        let Some(kind) = kind else {
            return Err(AutoError::excel(429, "ActiveX component can't create object"));
        };
        let wanted = match given(call, 1) {
            None => None,
            Some(name) => Some(name.as_text().ok_or_else(geometry::type_mismatch)?).filter(|name| !name.is_empty()),
        };
        let visible = given(call, 2).map_or(Ok(true), geometry::boolean)?;
        let added = self.change(target, |code| {
            let mut command = json!({"op": "add", "kind": kind, "left": 0, "top": 0});
            let own = code.drawn(module, |file| id.map(|id| Ok(drawn_node(file, id)?.name())).transpose())?;
            if let Some(own) = own {
                command["parent"] = json!(own);
            }
            if let Some(name) = &wanted {
                command["name"] = json!(name);
            }
            code.command(module, |_| bad_name(wanted.as_deref().unwrap_or_default()), &command)?;
            let (id, name) = code.drawn(module, |file| {
                let folder = match id {
                    Some(id) => drawn_node(file, id)?.nested.as_deref().ok_or(AutoError::Disconnected)?,
                    None => &file.root,
                };
                folder.children.last().map(|node| (node.id(), node.name())).ok_or(AutoError::Disconnected)
            })?;
            // The Forms Designer writes the name on what a person draws. What a macro adds begins without words.
            if matches!(*kind, "CheckBox" | "CommandButton" | "Frame" | "Label" | "OptionButton" | "ToggleButton") {
                code.command(module, broken, &json!({"op": "set", "name": name, "property": "Caption", "value": ""}))?;
            }
            if !visible {
                code.command(module, broken, &json!({"op": "set", "name": name, "property": "Visible", "value": false}))?;
            }
            Ok(id)
        })?;
        self.control_at(target, added)
    }

    fn remove_controls(&self, target: &ObjectRef, ids: Vec<u32>) -> Reply {
        let (_, module, _) = spot(target)?;
        self.change(target, |code| {
            for id in ids {
                // One that stood in a container that is gone is gone too.
                let Some(name) = code.drawn(module, |file| Ok(node(&file.root, id).map(Node::name)))? else { continue };
                code.command(module, broken, &json!({"op": "delete", "name": name}))?;
            }
            Ok(AutoValue::Empty)
        })
    }

    fn tab_object(workbook: u64, module: u32, own: &Node, at: usize) -> Reply {
        if let Some(nested) = &own.nested {
            let (name, _) = own.tab_items().map_err(broken)?.into_iter().nth(at).ok_or(AutoError::Disconnected)?;
            let page = nested.children.iter().find(|page| page.name() == name).ok_or(AutoError::Disconnected)?;
            return Ok(control_object(workbook, module, page));
        }
        Ok(of_forms("Tab", workbook, CodePlace::Tab(module, own.id(), at as u32)))
    }

    fn tab_names(&self, target: &ObjectRef) -> Result<Vec<String>, AutoError> {
        let (_, module, id) = spot(target)?;
        self.seen(target, |code| code.drawn(module, |file| {
            let items = drawn_node(file, id.ok_or(AutoError::Disconnected)?)?.tab_items().map_err(broken)?;
            Ok(items.into_iter().map(|(name, _)| name).collect())
        }))
    }

    fn tab_at(&self, target: &ObjectRef, at: usize) -> Reply {
        let (workbook, module, id) = spot(target)?;
        self.seen(target, |code| code.drawn(module, |file| {
            Self::tab_object(workbook, module, drawn_node(file, id.ok_or(AutoError::Disconnected)?)?, at)
        }))
    }

    fn add_tab(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        let id = id.ok_or(AutoError::Disconnected)?;
        let [name, caption] = [0, 1].map(|at| given(call, at).map(|value| value.as_text().ok_or_else(geometry::type_mismatch)).transpose());
        let (name, caption) = (name?, caption?);
        let count = self.tab_names(target)?.len();
        let at = match given(call, 2) {
            None => count,
            Some(at) => usize::try_from(geometry::integer(at)?).ok().filter(|at| *at <= count).ok_or_else(bad_call)?,
        };
        self.change(target, |code| {
            let own = code.drawn(module, |file| name_of(file, Some(id)))?;
            let mut command = json!({"op": "add_page", "name": own, "index": at});
            if let Some(caption) = caption.as_ref().or(name.as_ref()) {
                command["caption"] = json!(caption);
            }
            code.command(module, broken, &command)?;
            let Some(name) = name else { return Ok(()) };
            let page = code.drawn(module, |file| Ok(drawn_node(file, id)?.tab_items().map_err(broken)?[at].0.clone()))?;
            if code.drawn(module, |file| Ok(drawn_node(file, id)?.nested.is_some()))? {
                code.command(module, |_| wrong("Name"), &json!({"op": "rename", "name": page, "new": name}))
            } else {
                code.command(module, |_| wrong("Name"), &json!({"op": "set_page", "name": own, "index": at, "property": "Name", "value": name}))
            }
        })?;
        self.tab_at(target, at)
    }

    fn remove_tab(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (_, module, id) = spot(target)?;
        let names = self.tab_names(target)?;
        let at = removed(call.arg(0), &names)?;
        if names.len() == 1 {
            return Err(AutoError::not_modelled("a MultiPage or TabStrip without pages", CODE));
        }
        self.change(target, |code| {
            let own = code.drawn(module, |file| name_of(file, id))?;
            code.command(module, broken, &json!({"op": "delete_page", "name": own, "index": at}))?;
            Ok(AutoValue::Empty)
        })
    }

    fn tab_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let CodePlace::Tab(module, id, at) = *place(target)?.1 else { return Err(geometry::type_mismatch()) };
        let member = call.member.name.as_str();
        let tab = self.seen(target, |code| code.drawn(module, |file| {
            drawn_node(file, id)?.tabs().map_err(broken)?.into_iter().nth(at as usize).ok_or(AutoError::Disconnected)
        }))?;
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            return if member == "Index" { Ok(AutoValue::I4(at as i32)) } else { tab_value(&tab, member).ok_or_else(|| AutoError::not_modelled(call.label(), CODE)) };
        }
        let now = if matches!(member, "Visible" | "Enabled") { json!(true) } else { json!("") };
        self.change(target, |code| {
            let own = code.drawn(module, |file| name_of(file, Some(id)))?;
            if member == "Index" {
                return code.command(module, |_| wrong(member), &moved_tab(&own, at as usize, call.arg(0))?);
            }
            let value = entered(member, call.arg(0), &now)?;
            code.command(module, |_| wrong(member), &json!({"op": "set_page", "name": own, "index": at, "property": member, "value": value}))
        })?;
        Ok(AutoValue::Empty)
    }

    /// One of the `Properties` of a form.
    pub(super) fn form_property(&self, workbook: u64, module: u32, name: &str) -> Reply {
        let AutoValue::Object(form) = designer_of(workbook, module) else { return Err(AutoError::Disconnected) };
        match name {
            // The Forms Designer's own; the last two are objects that say nothing.
            "ShowToolbox" | "ShowGridDots" | "SnapToGrid" => return Ok(AutoValue::I4(-2)),
            "GridX" | "GridY" => return Ok(AutoValue::R4(0.0)),
            "_Font_Reserved" => return Err(no_member()),
            "Selected" => return Ok(AutoValue::Empty),
            _ => {}
        }
        if Descriptor::get().member(form.interface, name, InvokeKind::Get).is_some() {
            return self.invoke_named(&form, name, InvokeKind::Get, &[]);
        }
        self.seen(&form, |code| code.drawn(module, |file| {
            let look = described(file, None)?;
            Ok(match name {
                "Left" | "Top" => AutoValue::R4(place_on_screen(file, name) as f32),
                "StartUpPosition" => AutoValue::I2(look[name].as_i64().unwrap_or_default() as i16),
                "Width" | "Height" => AutoValue::R4(twips(look[name].as_f64().unwrap_or_default()) as f32),
                name => match look.get(name) {
                    Some(Value::Bool(value)) => AutoValue::Bool(*value),
                    Some(Value::String(text)) => AutoValue::text(text),
                    Some(value) => AutoValue::I4(value.as_i64().unwrap_or_default() as i32),
                    None => return Err(AutoError::not_modelled(format!("Properties(\"{name}\") of a UserForm"), CODE)),
                },
            })
        }))
    }

    pub(super) fn set_form_property(&self, workbook: u64, module: u32, name: &str, value: &AutoValue) -> Reply {
        let AutoValue::Object(form) = designer_of(workbook, module) else { return Err(AutoError::Disconnected) };
        // Excel takes these and leaves the form as it is: letters run from the right only under a language that does so.
        let below = matches!(name, "Width" | "Height") && geometry::integer(value).is_ok_and(|value| value < 0);
        if below || name == "RightToLeft" {
            return self.seen(&form, |_| Ok(AutoValue::Empty));
        }
        self.put_drawn(&form, name, value)
    }

    pub(super) fn register_form_design(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Method, Put, Putref};
        let descriptor = Descriptor::get();
        let known = |name: &str| DESIGNED.contains(&name) || OF_ITS_OWN.contains(&name);
        for class in KINDS.iter().chain(&["UserForm", "Page", "IControl"]) {
            let id = descriptor.id_in("MSForms", class).expect("a class of MSForms");
            for member in descriptor.members(descriptor.default_interface(id)) {
                let name = member.name.as_str();
                let handler: Handler<Self> = match member.invoke {
                    Get if known(name) => Self::design_get,
                    Put | Putref if name == "Font" => Self::set_design_font,
                    Put | Putref if known(name) => Self::design_put,
                    _ => continue,
                };
                handlers.on_in("MSForms", class, name, member.invoke, handler);
            }
        }
        handlers.on_in("MSForms", "IControl", "Move", Method, Self::move_control);
        handlers.on_in("MSForms", "IControl", "ZOrder", Method, Self::order_control);
        for member in ["SetFocus", "Select"] {
            handlers.on_in("MSForms", "IControl", member, Method, |m, t, c| {
                no_args(c)?;
                m.seen(t, |_| Ok(AutoValue::Empty))
            });
        }
        for member in ["Name", "Size", "Bold", "Italic", "Underline", "Strikethrough", "Weight", "Charset"] {
            for kind in [Get, Put] {
                handlers.on_in("MSForms", "Font", member, kind, Self::design_font);
                handlers.on_in("MSForms", "IFont", member, kind, Self::design_font);
            }
        }

        handlers.on_in("MSForms", "Controls", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.design_controls(t)?.len() as i32))
        });
        for member in ["Item", "_GetItemByIndex", "_GetItemByName"] {
            handlers.on_in("MSForms", "Controls", member, Method, |m, t, c| {
                let id = m.picked_control(t, c.arg(0))?;
                m.control_at(t, id)
            });
        }
        handlers.on_in("MSForms", "Controls", "_GetItemByID", Method, |m, t, c| {
            let id = number_of(c, 0)? as u32;
            if !m.design_controls(t)?.iter().any(|(own, _)| *own == id) {
                return Err(bad_call());
            }
            m.control_at(t, id)
        });
        handlers.on_in("MSForms", "Controls", "Add", Method, Self::add_design_control);
        handlers.on_in("MSForms", "Controls", "Remove", Method, |m, t, c| {
            let listed = m.design_controls(t)?;
            let names: Vec<_> = listed.iter().map(|(_, name)| name.clone()).collect();
            m.remove_controls(t, vec![listed[removed(c.arg(0), &names)?].0])
        });
        handlers.on_in("MSForms", "Controls", "Clear", Method, |m, t, c| {
            no_args(c)?;
            let ids = m.design_controls(t)?.into_iter().map(|(id, _)| id).collect();
            m.remove_controls(t, ids)
        });

        for class in ["Pages", "Tabs"] {
            handlers.on_in("MSForms", class, "Count", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(m.tab_names(t)?.len() as i32))
            });
            for member in ["Item", "_GetItemByIndex", "_GetItemByName"] {
                handlers.on_in("MSForms", class, member, Method, |m, t, c| m.tab_at(t, chosen(c.arg(0), &m.tab_names(t)?)?));
            }
            handlers.on_in("MSForms", class, "Add", Method, Self::add_tab);
            handlers.on_in("MSForms", class, "Remove", Method, Self::remove_tab);
        }
        for member in ["Name", "Caption", "ControlTipText", "Tag", "Accelerator", "Visible", "Enabled", "Index"] {
            for kind in [Get, Put] {
                handlers.on_in("MSForms", "Tab", member, kind, Self::tab_member);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What CalcForms reads of a design and macros of the object model name alike, macros can read here.
    #[test]
    fn every_designed_property_has_a_member() {
        let descriptor = Descriptor::get();
        let mut missing = Vec::new();
        for kind in KINDS {
            let mut file = calcforms_designer::blank("UserForm1", 240.0, 180.0).expect("a form");
            calcforms_designer::apply(&mut file, &json!({"op": "add", "kind": kind, "name": "Own"})).expect(kind);
            let own = controls(&file.root).into_iter().find(|node| node.name() == "Own").expect(kind);
            let look = calcforms_designer::control(own).expect(kind);
            let class = descriptor.default_interface(descriptor.id_in("MSForms", class(own)).expect(kind));
            let extender = descriptor.id_in("MSForms", "IControl").expect("the members of every control");
            for name in look.as_object().expect("an object").keys() {
                let known = descriptor.member(class, name, InvokeKind::Get).or_else(|| descriptor.member(extender, name, InvokeKind::Get));
                let mut here = DESIGNED.iter().chain(&OF_ITS_OWN);
                if known.is_some() && !here.any(|own| own.eq_ignore_ascii_case(name)) {
                    missing.push(format!("{kind}.{name}"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }
}
