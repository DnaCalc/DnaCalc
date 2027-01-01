use super::*;
use crate::projection::message;
use calc_object_model::Descriptor;
use calc_xml::{LiveRibbon, RibbonAnswer, RibbonArgument, RibbonDocument, RibbonInput, RibbonQuestion, XmlPart};
use std::collections::BTreeMap;
use windows::Win32::Graphics::Gdi::{BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC};
use windows::Win32::System::Com::STATFLAG_NONAME;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::Ole::IPicture;
use windows::Win32::System::Variant::{VAR_CHANGE_FLAGS, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_EMPTY, VT_I4, VT_NULL, VT_UNKNOWN, VariantChangeType};

/// The ribbon of one connected add-in.
pub(super) struct Provided {
    ui: Rc<Node>,
    live: LiveRibbon,
    /// The object of each control that the add-in was asked about, by id and tag.
    controls: RefCell<BTreeMap<(String, String), Rc<Node>>>,
}

/// What a COM add-in has on the ribbon.
#[derive(Clone, Debug, PartialEq)]
pub struct ComRibbon {
    pub progid: String,
    /// The loaded XLL that brought the add-in. The list of COM add-ins is without it ([`Office::listed`]).
    pub xll: Option<std::path::PathBuf>,
    pub ribbon: RibbonDocument,
    /// What its callbacks failed at. Their controls are off.
    pub errors: Vec<String>,
}

impl Office {
    pub(super) fn mark_ribbon_changed(&self) {
        self.ribbon_revision
            .set(self.ribbon_revision.get().wrapping_add(1));
    }

    pub(super) fn ribbon_handlers(handlers: &mut Handlers<Self>) {
        handlers.on(
            "IRibbonControl",
            "Id",
            InvokeKind::Get,
            Self::ribbon_control_id,
        );
        handlers.on(
            "IRibbonControl",
            "Tag",
            InvokeKind::Get,
            Self::ribbon_control_tag,
        );
        handlers.on(
            "IRibbonControl",
            "Context",
            InvokeKind::Get,
            Self::ribbon_context,
        );
        for name in ["Invalidate", "InvalidateControl"] {
            handlers.on(
                "IRibbonUI",
                name,
                InvokeKind::Method,
                Self::ribbon_invalidate,
            );
        }
    }

    fn ribbon_control_id(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        Ok(AutoValue::Text(self.node(target)?.ribbon_id.borrow().clone()))
    }

    fn ribbon_control_tag(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        Ok(AutoValue::Text(self.node(target)?.ribbon_tag.borrow().clone()))
    }

    pub(super) fn ribbon_context(&self, target: &ObjectRef, _: &Call<'_>) -> Result<AutoValue> {
        self.node(target)?;
        let state = self.state()?;
        let application = state.application();
        let descriptor = Descriptor::get();
        let interface = descriptor.default_interface(application.interface);
        let member = descriptor
            .member(interface, "ActiveWindow", InvokeKind::Get)
            .unwrap();
        state.call(
            &application,
            &Call {
                interface,
                member,
                args: vec![],
                lcid: 0,
            },
        )
    }

    fn ribbon_invalidate(&self, target: &ObjectRef, call: &Call<'_>) -> Result<AutoValue> {
        let ui = self.node(target)?;
        let node = self.node(&ui.parent)?;
        let data = node.addin.borrow().clone().ok_or(AutoError::Disconnected)?;
        let ribbon = data
            .ribbon
            .borrow()
            .clone()
            .ok_or(AutoError::Disconnected)?;
        let id = match call.member.name.as_str() {
            "Invalidate" => None,
            _ => match call.arg(0) {
                AutoValue::Text(id) => Some(id.to_string_lossy()),
                _ => return values::mismatch(),
            },
        };
        ribbon.live.invalidate(id.as_deref());
        self.mark_ribbon_changed();
        Ok(AutoValue::Empty)
    }

    pub(super) fn forget_ribbon(&self, addin: &Addin) {
        if let Some(ribbon) = addin.ribbon.take() {
            let mut nodes = self.nodes.borrow_mut();
            for node in std::iter::once(&ribbon.ui).chain(ribbon.controls.borrow().values()) {
                node.deleted.set(true);
                nodes.remove(&Self::key(node));
            }
        }
        addin.ribbon_initialized.set(false);
    }

    fn initialize_ribbon(&self, node: &Node, data: &Addin) -> Result<()> {
        let xml = data.xml.borrow().clone();
        if xml.is_empty() || data.ribbon_initialized.replace(true) {
            return Ok(());
        }
        let parsed = RibbonDocument::parse(&XmlPart::from_bytes("ribbon", xml.into_bytes())).map_err(|error| {
            AutoError::excel(1004, format!("{} ribbon XML: {error}", data.progid))
        })?;
        let on_load = parsed.root.attribute("onLoad").filter(|name| !name.is_empty()).map(str::to_owned);
        let ui = self.make(node.target.clone(), Role::RibbonUi)?;
        let ribbon = Rc::new(Provided { ui, live: LiveRibbon::new(parsed), controls: RefCell::default() });
        data.ribbon.replace(Some(ribbon.clone()));
        if let Some(name) = on_load {
            // An add-in without the callback, or whose callback fails, keeps its ribbon.
            let loaded = self.wrapped(&ribbon.ui).and_then(|ui| self.ribbon_invoke(data, &name, vec![ui]));
            if !data.connected.get() {
                loaded?;
            }
        }
        Ok(())
    }

    fn wrapped(&self, node: &Node) -> Result<VARIANT> {
        Ok(VARIANT::from(self.state()?.wrap(&node.target)?))
    }

    /// Call the add-in's procedure `name` with `arguments`, in their order.
    fn ribbon_invoke(&self, data: &Addin, name: &str, mut arguments: Vec<VARIANT>) -> Result<VARIANT> {
        let generation = data.generation.get();
        let _lease = data.lease.borrow().clone();
        let _screen = calc_xll_abi::AddinScreen::addin();
        // The ribbon of a VSTO add-in is an object of its own.
        let receiver: IDispatch = match Self::loader(data) {
            Some(loader) => vsto::offered::<IRibbonExtensibility>(&loader).and_then(|ribbon| ribbon.cast()),
            None => Self::extension(data)?.cast(),
        }
        .map_err(status)?;
        let name = BSTR::from(name);
        let mut dispid = 0;
        unsafe {
            receiver.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut dispid)
        }
        .map_err(status)?;
        if generation != data.generation.get() || !data.connected.get() {
            return failure(E_ABORT);
        }
        // The last one comes first.
        arguments.reverse();
        let params = DISPPARAMS {
            rgvarg: arguments.as_mut_ptr(),
            cArgs: arguments.len() as u32,
            ..Default::default()
        };
        let mut result = VARIANT::default();
        let mut exception = EXCEPINFO::default();
        let invoked = unsafe {
            receiver.Invoke(
                dispid,
                &GUID::zeroed(),
                0,
                DISPATCH_METHOD,
                &params,
                Some(&mut result),
                Some(&mut exception),
                None,
            )
        };
        unsafe { crate::events::clear_exception(&mut exception) };
        invoked.map_err(status)?;
        if generation != data.generation.get() || !data.connected.get() {
            return failure(E_ABORT);
        }
        Ok(result)
    }

    fn ribbon_control(&self, node: &Node, ribbon: &Provided, id: &str, tag: &str) -> Result<VARIANT> {
        let key = (id.to_owned(), tag.to_owned());
        let known = ribbon.controls.borrow().get(&key).cloned();
        let control = match known {
            Some(control) => control,
            None => {
                let control = self.make(node.target.clone(), Role::RibbonControl)?;
                control.ribbon_id.replace(text(id));
                control.ribbon_tag.replace(text(tag));
                ribbon.controls.borrow_mut().insert(key, control.clone());
                control
            }
        };
        self.wrapped(&control)
    }

    fn ribbon_answer(&self, node: &Node, data: &Addin, ribbon: &Provided, question: RibbonQuestion<'_>) -> RibbonAnswer {
        let asked = || {
            let mut arguments = match question.image {
                Some(name) => vec![VARIANT::from(name)],
                None => vec![self.ribbon_control(node, ribbon, question.id, question.tag)?],
            };
            arguments.extend(question.index.map(|index| VARIANT::from(index as i32)));
            self.ribbon_invoke(data, question.callback, arguments)
        };
        let answer = asked().and_then(|said| said_text(&said)).map_err(message);
        calc_xll_abi::log(|| {
            let said: String = format!("{answer:?}").chars().take(160).collect();
            format!("ribbon {} of {}: {} -> {said}", question.getter, question.id, question.callback)
        });
        answer
    }

    /// The connected add-ins that have a ribbon.
    fn ribbon_addins(&self) -> Result<Vec<(Rc<Node>, Rc<Addin>)>> {
        if self.addin_mode.get() == AddinMode::Disabled || self.addins.get().is_none() {
            return Ok(Vec::new());
        }
        let collection = self.addins()?;
        let nodes = self.children(&collection).into_iter();
        Ok(nodes.filter_map(|node| {
            let data = node.addin.borrow().clone().filter(|data| data.connected.get())?;
            Some((node, data))
        }).collect())
    }

    pub fn com_ribbons(&self) -> Result<Vec<ComRibbon>> {
        if self.addin_mode.get() == AddinMode::Disabled || self.addins.get().is_none() {
            return Ok(Vec::new());
        }
        self.ribbons()?;
        let state = self.state()?;
        let mut ribbons = Vec::new();
        for (node, data) in self.ribbon_addins()? {
            self.initialize_ribbon(&node, &data)?;
            let Some(provided) = data.ribbon.borrow().clone() else { continue };
            let (ribbon, errors) = provided.live.snapshot(&mut |question| self.ribbon_answer(&node, &data, &provided, question));
            // Its answers can have ended it.
            if data.connected.get() {
                let xll = match &data.server {
                    Server::InProcess(path) if Self::is_xll(&state, &data.server) => Some(path.clone()),
                    _ => None,
                };
                ribbons.push(ComRibbon { progid: data.progid.clone(), xll, ribbon, errors });
            }
        }
        Ok(ribbons)
    }

    fn with_ribbon<T>(&self, progid: &str, with: impl FnOnce(&Node, &Addin, &Provided, &RibbonDocument) -> std::result::Result<T, String>) -> std::result::Result<T, String> {
        let addins = self.ribbon_addins().map_err(message)?;
        let (node, data) = addins.into_iter().find(|(_, data)| data.progid.eq_ignore_ascii_case(progid)).ok_or("The add-in is not loaded.")?;
        let provided = data.ribbon.borrow().clone().ok_or("The add-in has no buttons.")?;
        let (shown, _) = provided.live.snapshot(&mut |question| self.ribbon_answer(&node, &data, &provided, question));
        with(&node, &data, &provided, &shown)
    }

    pub fn use_ribbon(&self, progid: &str, id: &str, input: RibbonInput) -> std::result::Result<(), String> {
        self.with_ribbon(progid, |node, data, provided, shown| {
            let call = provided.live.used(shown, id, input, false)?;
            self.mark_ribbon_changed();
            let tag = tag_of(&shown.root, id).unwrap_or_default();
            let mut arguments = vec![self.ribbon_control(node, provided, id, tag).map_err(message)?];
            arguments.extend(call.arguments.into_iter().map(|argument| match argument {
                RibbonArgument::Bool(on) => VARIANT::from(on),
                RibbonArgument::Text(text) => VARIANT::from(text.as_str()),
                RibbonArgument::Number(number) => VARIANT::from(number as i32),
            }));
            self.ribbon_invoke(data, &call.callback, arguments).map(drop).map_err(|why| format!("{}: {}", call.callback, message(why)))
        })
    }

    pub fn ribbon_menu_opens(&self, progid: &str, menu: &str) -> std::result::Result<(), String> {
        self.with_ribbon(progid, |_, _, provided, shown| {
            if provided.live.opens(shown, menu) {
                self.mark_ribbon_changed();
            }
            Ok(())
        })
    }
}

fn tag_of<'a>(element: &'a calc_xml::RibbonElement, id: &str) -> Option<&'a str> {
    if element.id() == Some(id) {
        return element.attribute("tag");
    }
    element.children.iter().find_map(|child| tag_of(child, id))
}

/// A callback's result as the text of an attribute.
fn said_text(said: &VARIANT) -> Result<Option<String>> {
    match said.vt() {
        VT_EMPTY | VT_NULL => Ok(None),
        VT_BOOL => Ok(Some(bool::try_from(said).map_err(status)?.to_string())),
        VT_BSTR => Ok(Some(BSTR::try_from(said).map_err(status)?.to_string())),
        // A picture. One that the page cannot show is as good as none.
        VT_DISPATCH | VT_UNKNOWN => {
            // A VARIANT gives its object only as the kind it says.
            let object = windows::core::IUnknown::try_from(said).or_else(|_| IDispatch::try_from(said)?.cast());
            let picture = object.and_then(|object| picture_file(&object).or_else(|why| net_bitmap(&object).map_err(|_| why)));
            if let Err(why) = &picture {
                calc_xll_abi::log(|| format!("a picture of the ribbon: {why}"));
            }
            Ok(picture.ok().and_then(crate::picture::address))
        }
        _ => {
            let mut told = VARIANT::default();
            unsafe { VariantChangeType(&mut told, said, VAR_CHANGE_FLAGS(0), VT_BSTR) }.map_err(status)?;
            Ok(Some(BSTR::try_from(&told).map_err(status)?.to_string()))
        }
    }
}

#[cfg(test)]
#[test]
fn a_picture_comes_as_either_kind_of_object() {
    use windows::Win32::System::Ole::{IPictureDisp, OleInitialize, OleLoadPicture};
    // One red pixel, of 24 bits.
    let mut file = b"BM".to_vec();
    for word in [58u32, 0, 54, 40, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0, 0x00ff_0000] {
        file.extend(word.to_le_bytes());
    }
    unsafe {
        let _ = OleInitialize(None);
        let stream = CreateStreamOnHGlobal(Default::default(), true).unwrap();
        stream.Write(file.as_ptr().cast(), file.len() as u32, None).ok().unwrap();
        stream.Seek(0, STREAM_SEEK_SET, None).unwrap();
        let mut made = std::ptr::null_mut();
        OleLoadPicture(&stream, file.len() as i32, false, &IPictureDisp::IID, &mut made).unwrap();
        let picture = IPictureDisp::from_raw(made);
        let dispatch: IDispatch = picture.cast().unwrap();
        let unknown: windows::core::IUnknown = picture.cast().unwrap();
        for said in [VARIANT::from(dispatch), VARIANT::from(unknown)] {
            let shown = said_text(&said).unwrap().expect("a picture");
            assert!(shown.starts_with("data:image/bmp;base64,Qk"), "{shown}");
        }
    }
}

#[cfg(test)]
#[windows::core::implement(IDispatch)]
struct NetBitmap;

#[cfg(test)]
impl windows::Win32::System::Com::IDispatch_Impl for NetBitmap_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> windows::core::Result<windows::Win32::System::Com::ITypeInfo> {
        Err(E_FAIL.into())
    }
    fn GetIDsOfNames(&self, _: *const GUID, names: *const PCWSTR, _: u32, _: u32, ids: *mut i32) -> windows::core::Result<()> {
        unsafe {
            assert_eq!((*names).to_string().unwrap(), "GetHbitmap");
            *ids = 7;
        }
        Ok(())
    }
    fn Invoke(
        &self, dispid: i32, _: *const GUID, _: u32, _: windows::Win32::System::Com::DISPATCH_FLAGS, _: *const DISPPARAMS, result: *mut VARIANT,
        _: *mut windows::Win32::System::Com::EXCEPINFO, _: *mut u32,
    ) -> windows::core::Result<()> {
        assert_eq!(dispid, 7);
        // What .NET answers for an opaque, a half and a wholly see-through pixel of the color 200, 100, 50.
        let pixels = [[0x32u8, 0x64, 0xc8, 0xff], [0x82, 0x9b, 0xcd, 0x80], [0xd3, 0xd3, 0xd3, 0]];
        let bitmap = unsafe { windows::Win32::Graphics::Gdi::CreateBitmap(3, 1, 1, 32, Some(pixels.as_ptr().cast())) };
        unsafe { *result = VARIANT::from(bitmap.0 as isize as i32) };
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn a_net_bitmap_is_a_picture() {
    let bitmap: IDispatch = NetBitmap.into();
    let file = net_bitmap(&bitmap.cast().unwrap()).unwrap();
    assert_eq!(file[54..58], [50, 100, 200, 255]);
    assert_eq!((file[61], file[62..].to_vec()), (128, vec![0; 4]));
    assert!(said_text(&VARIANT::from(bitmap)).unwrap().unwrap().starts_with("data:image/bmp;base64,Qk"));
}

/// A .NET Bitmap is no picture object, but Excel takes it, and the LoadImage of Excel-DNA gives one. It makes a bitmap of
/// Windows from itself when it is asked for that by name, as tools/excel-dna-templates-trial/pictures.ps1 shows.
fn net_bitmap(object: &windows::core::IUnknown) -> windows::core::Result<Vec<u8>> {
    let asked: IDispatch = object.cast()?;
    let name = BSTR::from("GetHbitmap");
    let (mut dispid, mut given, mut handle) = (0, VARIANT::default(), VARIANT::default());
    unsafe {
        asked.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut dispid)?;
        asked.Invoke(dispid, &GUID::zeroed(), 0, DISPATCH_METHOD, &DISPPARAMS::default(), Some(&mut given), None, None)?;
        // A handle of Windows means the same in 32 bits.
        VariantChangeType(&mut handle, &given, VAR_CHANGE_FLAGS(0), VT_I4)?;
        let bitmap = HBITMAP(handle.Anonymous.Anonymous.Anonymous.lVal as isize as *mut _);
        let pixels = pixels_of(bitmap);
        // The caller of GetHbitmap owns it.
        let _ = DeleteObject(bitmap.into());
        let (width, height, mut pixels) = pixels.ok_or(E_FAIL)?;
        crate::picture::without_gray(&mut pixels);
        Ok(crate::picture::bitmap_file(width, height, &pixels))
    }
}

/// A bitmap's width, height and pixels of 32 bits, from the lowest line up.
unsafe fn pixels_of(bitmap: HBITMAP) -> Option<(i32, i32, Vec<u8>)> {
    let mut about = BITMAP::default();
    unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut about).cast())) };
    let (width, height) = (about.bmWidth, about.bmHeight);
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return None;
    }
    let mut pixels = vec![0; width as usize * height as usize * 4];
    let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: height, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut wanted = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let lines = unsafe {
        let screen = GetDC(None);
        let lines = GetDIBits(screen, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut wanted, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        lines
    };
    (lines == height).then_some((width, height, pixels))
}

/// The file that a picture object writes of itself.
fn picture_file(object: &windows::core::IUnknown) -> windows::core::Result<Vec<u8>> {
    let picture: IPicture = object.cast()?;
    unsafe {
        let stream = CreateStreamOnHGlobal(Default::default(), true)?;
        picture.SaveAsFile(&stream, true)?;
        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}
