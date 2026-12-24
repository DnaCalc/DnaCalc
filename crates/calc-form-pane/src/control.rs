//! The control as Excel and other programs see it: the interfaces of an ActiveX control that is active in its place.

use crate::Told;
use crate::window::Pane;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use windows::Win32::Foundation::{
    DISP_E_MEMBERNOTFOUND, DISP_E_UNKNOWNNAME, E_FAIL, E_NOTIMPL, E_POINTER, HWND, OLE_E_NOTRUNNING, RECT, RECTL, S_FALSE, S_OK, SIZE,
};
use windows::Win32::Graphics::Gdi::{HDC, LOGPALETTE};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, TranslateMessage};
use windows::core::{BOOL, Error, GUID, HRESULT, IUnknown, IUnknownImpl, Interface, OutRef, PCWSTR, PWSTR, Ref, Result, implement, w};

/// Nothing is registered under it: it only tells the class apart.
const CLASS: GUID = GUID::from_u128(0x7c1e4f0a_53b8_4d0e_9a57_2f6b8f1c30d4);
/// Hundredths of a millimeter in an inch.
const HIMETRIC: i32 = 2540;

/// The place that the program around the control gives it.
#[derive(Default)]
pub struct Site {
    client: RefCell<Option<IOleClientSite>>,
    /// The frame that gets the control as its active one, while the control is in its place.
    frame: RefCell<Option<IOleInPlaceFrame>>,
    active: RefCell<Option<IOleInPlaceActiveObject>>,
    in_place: Cell<bool>,
    has_keys: Cell<bool>,
    ui_active: Cell<bool>,
}

impl Site {
    fn as_<T: Interface>(&self) -> Option<T> {
        self.client.borrow().as_ref()?.cast().ok()
    }

    /// The window got the focus, or lost it: the program sends keys here only while it knows of the focus.
    pub fn focused(&self, has: bool) {
        if self.has_keys.replace(has) == has {
            return;
        }
        if has {
            self.ui_active.set(true);
            if let Some(site) = self.as_::<IOleInPlaceSite>() {
                let _ = unsafe { site.OnUIActivate() };
            }
            let (frame, active) = (self.frame.borrow().clone(), self.active.borrow().clone());
            if let (Some(frame), Some(active)) = (frame, active) {
                let _ = unsafe { frame.SetActiveObject(&active, w!("CalcForms")) };
            }
        }
        if let Some(site) = self.as_::<IOleControlSite>() {
            let _ = unsafe { site.OnFocus(has) };
        }
    }

    /// Offers the program a key that the form has no use for. Gives whether it took the key.
    pub fn offers(&self, message: &MSG, shift: i16) -> bool {
        let Some(site) = self.as_::<IOleControlSite>() else { return false };
        // The wrapper of this method can't tell S_FALSE, "not taken", from S_OK.
        let told = unsafe { (Interface::vtable(&site).TranslateAccelerator)(site.as_raw(), message, KEYMODIFIERS(shift as u32)) };
        told == S_OK
    }

    /// The form is no longer the active one: the program stops asking it about keys. Losing the focus alone
    /// doesn't say so.
    pub fn ui_deactivate(&self) {
        // The program may ask for the same while it hears of it.
        if !self.ui_active.replace(false) {
            return;
        }
        let frame = self.frame.borrow().clone();
        if let Some(frame) = frame {
            let _ = unsafe { frame.SetActiveObject(None, PCWSTR::null()) };
        }
        if let Some(site) = self.as_::<IOleInPlaceSite>() {
            let _ = unsafe { site.OnUIDeactivate(false) };
        }
    }
}

#[implement(IDispatch, IOleObject, IOleInPlaceObject, IOleInPlaceActiveObject, IOleControl, IPersistStreamInit, IViewObject2)]
struct Control {
    pane: Rc<Pane>,
    extent: Cell<SIZE>,
    advice: RefCell<Option<IOleAdviseHolder>>,
}

pub fn make(told: Option<(Told, *mut c_void)>) -> IUnknown {
    // 240 by 400 points, until the program gives it a place.
    let extent = Cell::new(SIZE { cx: 240 * HIMETRIC / 72, cy: 400 * HIMETRIC / 72 });
    let control: IDispatch = Control { pane: Pane::new(told), extent, advice: RefCell::default() }.into();
    // Every QueryInterface for IUnknown gives this pointer.
    control.cast().unwrap_or_else(|_| control.into())
}

/// The pane of a control that this library made.
pub fn pane_of(control: &IUnknown) -> Option<Rc<Pane>> {
    let control = control.cast_object_ref::<Control>().ok()?;
    Some(control.pane.clone())
}

fn none<T>(code: HRESULT) -> Result<T> {
    Err(Error::from_hresult(code))
}

impl Control_Impl {
    fn activate(&self, parent: HWND, at: *const RECT) -> Result<()> {
        let site = &self.pane.site;
        if site.in_place.get() {
            self.pane.show_window(true);
            return Ok(());
        }
        let Some(place) = site.as_::<IOleInPlaceSite>() else { return none(E_FAIL) };
        unsafe { place.CanInPlaceActivate()? };
        unsafe { place.OnInPlaceActivate()? };
        let (mut frame, mut document) = (None, None);
        let (mut own, mut clip) = (RECT::default(), RECT::default());
        let mut keys = OLEINPLACEFRAMEINFO { cb: size_of::<OLEINPLACEFRAMEINFO>() as u32, ..Default::default() };
        let known = unsafe { place.GetWindowContext(&mut frame, &mut document, &mut own, &mut clip, &mut keys) };
        if known.is_err()
            && let Some(at) = unsafe { at.as_ref() }
        {
            own = *at;
        }
        let parent = unsafe { place.GetWindow() }.unwrap_or(parent);
        if let Err(why) = self.pane.place(parent, own) {
            let _ = unsafe { place.OnInPlaceDeactivate() };
            return Err(why);
        }
        *site.frame.borrow_mut() = frame;
        *site.active.borrow_mut() = Some(self.to_interface());
        site.in_place.set(true);
        if let Some(client) = site.client.borrow().clone() {
            let _ = unsafe { client.ShowObject() };
        }
        Ok(())
    }

    fn deactivate(&self) {
        let site = &self.pane.site;
        if !site.in_place.replace(false) {
            return;
        }
        self.pane.close_window();
        site.has_keys.set(false);
        site.ui_deactivate();
        let frame = site.frame.borrow_mut().take();
        // The control held itself for the frame.
        let own = site.active.borrow_mut().take();
        if let Some(place) = site.as_::<IOleInPlaceSite>() {
            let _ = unsafe { place.OnInPlaceDeactivate() };
        }
        drop((frame, own));
    }
}

impl IOleObject_Impl for Control_Impl {
    fn SetClientSite(&self, site: Ref<'_, IOleClientSite>) -> Result<()> {
        if site.is_none() {
            self.deactivate();
        }
        let before = self.pane.site.client.replace(site.cloned());
        drop(before);
        Ok(())
    }
    fn GetClientSite(&self) -> Result<IOleClientSite> {
        self.pane.site.client.borrow().clone().ok_or_else(|| Error::from_hresult(E_FAIL))
    }
    fn SetHostNames(&self, _: &PCWSTR, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn Close(&self, _: &OLECLOSE) -> Result<()> {
        self.deactivate();
        let advice = self.advice.borrow().clone();
        if let Some(advice) = advice {
            let _ = unsafe { advice.SendOnClose() };
        }
        Ok(())
    }
    fn SetMoniker(&self, _: &OLEWHICHMK, _: Ref<'_, IMoniker>) -> Result<()> {
        none(E_NOTIMPL)
    }
    fn GetMoniker(&self, _: &OLEGETMONIKER, _: &OLEWHICHMK) -> Result<IMoniker> {
        none(E_NOTIMPL)
    }
    fn InitFromData(&self, _: Ref<'_, IDataObject>, _: BOOL, _: u32) -> Result<()> {
        none(E_NOTIMPL)
    }
    fn GetClipboardData(&self, _: u32) -> Result<IDataObject> {
        none(E_NOTIMPL)
    }
    fn DoVerb(&self, verb: i32, _: *const MSG, _: Ref<'_, IOleClientSite>, _: i32, parent: HWND, at: *const RECT) -> Result<()> {
        match OLEIVERB(verb) {
            OLEIVERB_PRIMARY | OLEIVERB_SHOW | OLEIVERB_INPLACEACTIVATE => self.activate(parent, at),
            OLEIVERB_UIACTIVATE => {
                self.activate(parent, at)?;
                if let Some(window) = self.pane.window() {
                    let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(window)) };
                }
                Ok(())
            }
            OLEIVERB_HIDE => {
                self.pane.show_window(false);
                Ok(())
            }
            _ => none(E_NOTIMPL),
        }
    }
    fn EnumVerbs(&self) -> Result<IEnumOLEVERB> {
        none(E_NOTIMPL)
    }
    fn Update(&self) -> Result<()> {
        Ok(())
    }
    fn IsUpToDate(&self) -> Result<()> {
        Ok(())
    }
    fn GetUserClassID(&self) -> Result<GUID> {
        Ok(CLASS)
    }
    fn GetUserType(&self, _: &USERCLASSTYPE) -> Result<PWSTR> {
        const NAME: &[u16] = &[67, 97, 108, 99, 70, 111, 114, 109, 115, 0]; // CalcForms
        let text = unsafe { CoTaskMemAlloc(size_of_val(NAME)) }.cast::<u16>();
        if text.is_null() {
            return none(E_FAIL);
        }
        unsafe { text.copy_from_nonoverlapping(NAME.as_ptr(), NAME.len()) };
        Ok(PWSTR(text))
    }
    fn SetExtent(&self, _: DVASPECT, size: *const SIZE) -> Result<()> {
        match unsafe { size.as_ref() } {
            Some(size) => self.extent.set(*size),
            None => return none(E_POINTER),
        }
        Ok(())
    }
    fn GetExtent(&self, _: DVASPECT) -> Result<SIZE> {
        Ok(self.extent.get())
    }
    fn Advise(&self, sink: Ref<'_, IAdviseSink>) -> Result<u32> {
        let mut advice = self.advice.borrow_mut();
        if advice.is_none() {
            *advice = Some(unsafe { CreateOleAdviseHolder()? });
        }
        match advice.as_ref() {
            Some(advice) => unsafe { advice.Advise(sink.as_ref()) },
            None => none(E_FAIL),
        }
    }
    fn Unadvise(&self, connection: u32) -> Result<()> {
        match self.advice.borrow().as_ref() {
            Some(advice) => unsafe { advice.Unadvise(connection) },
            None => none(E_FAIL),
        }
    }
    fn EnumAdvise(&self) -> Result<IEnumSTATDATA> {
        none(E_NOTIMPL)
    }
    fn GetMiscStatus(&self, _: DVASPECT) -> Result<OLEMISC> {
        let what =
            [OLEMISC_RECOMPOSEONRESIZE, OLEMISC_CANTLINKINSIDE, OLEMISC_INSIDEOUT, OLEMISC_ACTIVATEWHENVISIBLE, OLEMISC_SETCLIENTSITEFIRST];
        Ok(OLEMISC(what.iter().fold(0, |all, one| all | one.0)))
    }
    fn SetColorScheme(&self, _: *const LOGPALETTE) -> Result<()> {
        Ok(())
    }
}

impl IOleWindow_Impl for Control_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        self.pane.window().ok_or_else(|| Error::from_hresult(E_FAIL))
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        none(E_NOTIMPL)
    }
}

impl IOleInPlaceObject_Impl for Control_Impl {
    fn InPlaceDeactivate(&self) -> Result<()> {
        self.deactivate();
        Ok(())
    }
    fn UIDeactivate(&self) -> Result<()> {
        self.pane.site.ui_deactivate();
        Ok(())
    }
    fn SetObjectRects(&self, at: *const RECT, _: *const RECT) -> Result<()> {
        let (Some(at), Some(window)) = (unsafe { at.as_ref() }, self.pane.window()) else { return none(E_FAIL) };
        let parent = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(window)? };
        self.pane.place(parent, *at)
    }
    fn ReactivateAndUndo(&self) -> Result<()> {
        none(E_NOTIMPL)
    }
}

impl IOleInPlaceActiveObject_Impl for Control_Impl {
    /// The program asks before it takes a key as one of its own shortcuts.
    fn TranslateAccelerator(&self, message: *const MSG) -> Result<()> {
        let Some(message) = (unsafe { message.as_ref() }) else { return none(S_FALSE) };
        if !self.pane.wants(message) {
            return if self.pane.offers_escape(message) { Ok(()) } else { none(S_FALSE) };
        }
        unsafe {
            let _ = TranslateMessage(message);
            DispatchMessageW(message);
        }
        Ok(())
    }
    fn OnFrameWindowActivate(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnDocWindowActivate(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn ResizeBorder(&self, _: *const RECT, _: Ref<'_, IOleInPlaceUIWindow>, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn EnableModeless(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

impl IOleControl_Impl for Control_Impl {
    fn GetControlInfo(&self, info: *mut CONTROLINFO) -> Result<()> {
        let Some(info) = (unsafe { info.as_mut() }) else { return none(E_POINTER) };
        *info = CONTROLINFO { cb: size_of::<CONTROLINFO>() as u32, ..Default::default() };
        Ok(())
    }
    fn OnMnemonic(&self, _: *const MSG) -> Result<()> {
        Ok(())
    }
    fn OnAmbientPropertyChange(&self, _: i32) -> Result<()> {
        Ok(())
    }
    fn FreezeEvents(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

impl IPersist_Impl for Control_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(CLASS)
    }
}

/// The owner says what the form shows each time, so nothing is saved.
impl IPersistStreamInit_Impl for Control_Impl {
    fn IsDirty(&self) -> HRESULT {
        S_FALSE
    }
    fn Load(&self, _: Ref<'_, IStream>) -> Result<()> {
        Ok(())
    }
    fn Save(&self, _: Ref<'_, IStream>, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn GetSizeMax(&self) -> Result<u64> {
        Ok(0)
    }
    fn InitNew(&self) -> Result<()> {
        Ok(())
    }
}

impl IViewObject_Impl for Control_Impl {
    fn Draw(&self, _: DVASPECT, _: i32, _: *mut c_void, _: *const DVTARGETDEVICE, _: HDC, surface: HDC, at: *const RECTL, _: *const RECTL, _: isize, _: usize) -> Result<()> {
        let Some(at) = (unsafe { at.as_ref() }) else { return none(E_POINTER) };
        self.pane.draw(surface, RECT { left: at.left, top: at.top, right: at.right, bottom: at.bottom });
        Ok(())
    }
    fn GetColorSet(&self, _: DVASPECT, _: i32, _: *mut c_void, _: *const DVTARGETDEVICE, _: HDC, _: *mut *mut LOGPALETTE) -> Result<()> {
        none(E_NOTIMPL)
    }
    fn Freeze(&self, _: DVASPECT, _: i32, _: *mut c_void, _: *mut u32) -> Result<()> {
        none(E_NOTIMPL)
    }
    fn Unfreeze(&self, _: u32) -> Result<()> {
        none(E_NOTIMPL)
    }
    fn SetAdvise(&self, _: DVASPECT, _: u32, _: Ref<'_, IAdviseSink>) -> Result<()> {
        Ok(())
    }
    fn GetAdvise(&self, _: *mut u32, _: *mut u32, _: OutRef<'_, IAdviseSink>) -> Result<()> {
        none(OLE_E_NOTRUNNING)
    }
}

impl IViewObject2_Impl for Control_Impl {
    fn GetExtent(&self, _: DVASPECT, _: i32, _: *const DVTARGETDEVICE) -> Result<SIZE> {
        Ok(self.extent.get())
    }
}

/// A task pane's `ContentControl` is an `IDispatch`. This one has no members: the owner uses the library's functions.
impl IDispatch_Impl for Control_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        none(E_NOTIMPL)
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        none(DISP_E_UNKNOWNNAME)
    }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        none(DISP_E_MEMBERNOTFOUND)
    }
}
