//! The window of a control: it draws the form, and gives it the mouse and the keys.

use crate::Told;
use crate::control::Site;
use crate::letters::Letters;
use dna_forms::{Event, Form, Look, runtime, wire};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateSolidBrush, DIB_RGB_COLORS, DeleteObject, EndPaint, FillRect, HDC,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, ScreenToClient, StretchDIBits,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_F6,
    VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("CalcFormsPane");
/// The clock of a press that is held.
const REPEAT: usize = 1;
/// The clock and the message of the way back to Excel's sheet.
const LEAVE: usize = 2;
const LEAVE_STEP: u32 = WM_APP + 1;
/// More presses of F6 than Excel has parts to go through.
const MOST_PRESSES: u32 = 12;
const V: i16 = 86;

type Result<T> = std::result::Result<T, String>;

/// One control's form and window.
pub struct Pane {
    told: Option<(Told, *mut c_void)>,
    pub site: Site,
    window: Cell<HWND>,
    open: RefCell<Option<Open>>,
    letters: Letters,
    /// The control that gets the focus back when the window does.
    last_focus: RefCell<Option<String>>,
    /// The room that the owner was told last.
    room: Cell<(i32, i32, u32)>,
    repeats: Cell<u32>,
    held: Cell<(i32, i32)>,
    failure: RefCell<Option<String>>,
    /// While the pane goes back to the sheet: the presses of F6 so far, and the window that got the last one.
    leaving: Cell<Option<(u32, HWND)>>,
}

struct Open {
    form: Form,
    board: runtime::Board,
    scene: Option<calcforms_pal::scene::Scene>,
    /// The picture for a number of pixels in an inch.
    picture: Option<(u32, tiny_skia::Pixmap)>,
}

fn is_class(window: HWND, name: &str) -> bool {
    let mut read = [0; 16];
    let length = unsafe { GetClassNameW(window, &mut read) };
    String::from_utf16_lossy(&read[..length.max(0) as usize]) == name
}

fn module() -> HINSTANCE {
    let mut found = Default::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // An address of this library names it, whatever program it is in.
    let _ = unsafe { GetModuleHandleExW(flags, PCWSTR(module as *const () as *const u16), &mut found) };
    found.into()
}

fn low(value: isize) -> i32 {
    i32::from(value as i16)
}

fn high(value: isize) -> i32 {
    i32::from((value >> 16) as i16)
}

fn shift_state() -> i16 {
    let down = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| i16::from(unsafe { GetKeyState(key.0.into()) } < 0);
    down(VK_SHIFT) | down(VK_CONTROL) << 1 | down(VK_MENU) << 2
}

impl Pane {
    pub fn new(told: Option<(Told, *mut c_void)>) -> Rc<Self> {
        Rc::new(Self {
            told,
            site: Site::default(),
            window: Cell::default(),
            open: RefCell::default(),
            letters: Letters,
            last_focus: RefCell::default(),
            room: Cell::default(),
            repeats: Cell::default(),
            held: Cell::default(),
            failure: RefCell::default(),
            leaving: Cell::default(),
        })
    }

    pub fn window(&self) -> Option<HWND> {
        Some(self.window.get()).filter(|window| !window.is_invalid())
    }

    /// Put the window into `parent`, or move it there.
    pub fn place(self: &Rc<Self>, parent: HWND, at: RECT) -> windows::core::Result<()> {
        let (wide, tall) = (at.right - at.left, at.bottom - at.top);
        if let Some(window) = self.window() {
            return unsafe { MoveWindow(window, at.left, at.top, wide, tall, true) };
        }
        let module = module();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
            lpszClassName: CLASS,
            ..Default::default()
        };
        // The second time it is there already.
        unsafe { RegisterClassW(&class) };
        let own = Rc::into_raw(self.clone());
        let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_TABSTOP;
        let made = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), style, at.left, at.top, wide, tall, Some(parent), None, Some(module), Some(own.cast()))
        };
        if made.is_err() && self.window().is_none() {
            // It never came to its first message, so no window holds it.
            drop(unsafe { Rc::from_raw(own) });
        }
        made.map(drop)
    }

    pub fn show_window(&self, shown: bool) {
        if let Some(window) = self.window() {
            let _ = unsafe { ShowWindow(window, if shown { SW_SHOWNA } else { SW_HIDE }) };
        }
    }

    pub fn close_window(&self) {
        if let Some(window) = self.window() {
            let _ = unsafe { DestroyWindow(window) };
        }
    }

    fn dpi(&self) -> u32 {
        self.window().map_or(96, |window| unsafe { GetDpiForWindow(window) }).max(48)
    }

    fn tell(&self, event: &serde_json::Value) {
        if let Some((told, context)) = self.told {
            let text = HSTRING::from(event.to_string());
            unsafe { told(context, PCWSTR(text.as_ptr())) };
        }
    }

    /// Tell the owner of a new room, when it is one.
    fn tell_room(&self) {
        let Some(window) = self.window() else { return };
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(window, &mut client) };
        let room = (client.right, client.bottom, self.dpi());
        if room.0 > 0 && room.1 > 0 && self.room.replace(room) != room {
            let points = 72.0 / f64::from(room.2);
            self.tell(&wire::resized(f64::from(room.0) * points, f64::from(room.1) * points));
        }
    }

    pub fn show(&self, json: &str) -> Result<()> {
        let form = wire::form(json)?;
        let mut open = self.open.try_borrow_mut().map_err(|_| "the form is being drawn")?;
        match open.as_mut() {
            Some(open) => open.board.update(&form, Look::default())?,
            None => {
                runtime::use_shaper(Arc::new(self.letters));
                let mut board = runtime::Board::open(&form, Look::default())?;
                // The pane opens beside the sheet, which keeps the keys.
                *self.last_focus.borrow_mut() = board.focused()?;
                board.leave()?;
                *open = Some(Open { form: form.clone(), board, scene: None, picture: None });
            }
        }
        if let Some(open) = open.as_mut() {
            open.form = form;
        }
        drop(open);
        self.draw_anew();
        Ok(())
    }

    fn draw_anew(&self) {
        if let Some(window) = self.window() {
            let _ = unsafe { InvalidateRect(Some(window), None, false) };
        }
    }

    /// Give the form an input, and its owner what came of it, once the form is free for the answer.
    fn input(&self, act: impl FnOnce(&mut runtime::Board) -> Result<Vec<Event>>) {
        let (events, copied) = {
            // A message of the window inside another one's, as when the owner shows a message box, has to wait: it is lost.
            let Ok(mut open) = self.open.try_borrow_mut() else { return };
            let Some(open) = open.as_mut() else { return };
            let events = act(&mut open.board);
            if let Ok(Some(scene)) = open.board.scene() {
                (open.scene, open.picture) = (Some(scene), None);
            }
            (events, open.board.copied().ok().flatten())
        };
        if let Some(copied) = copied {
            let _ = clipboard_win::set_clipboard_string(&copied);
        }
        self.draw_anew();
        match events {
            Ok(events) => events.iter().filter_map(wire::event).for_each(|event| self.tell(&event)),
            Err(why) => *self.failure.borrow_mut() = Some(why),
        }
    }

    fn mouse(&self, kind: &str, x: i32, y: i32, button: i16) {
        let points = 72.0 / f64::from(self.dpi());
        let (x, y) = ((f64::from(x) * points).round() as i32, (f64::from(y) * points).round() as i32);
        self.held.set((x, y));
        let shift = shift_state();
        let mut again = None;
        self.input(|board| {
            let events = board.mouse(kind, x, y, button, shift);
            if matches!(kind, "mousedown" | "dblclick") {
                again = board.repeat_delay()?;
            }
            events
        });
        if let Some((delay, window)) = again.zip(self.window()) {
            // The first repeat comes later than the others.
            self.repeats.set(delay as u32);
            unsafe { SetTimer(Some(window), REPEAT, (delay as u32).saturating_mul(5), None) };
        }
    }

    fn stop_repeats(&self) {
        if self.repeats.take() > 0
            && let Some(window) = self.window()
        {
            let _ = unsafe { KillTimer(Some(window), REPEAT) };
        }
    }

    /// Gives the keys back to the program around the pane.
    ///
    /// Excel 16 shows no cell editor when only the focus moves to its sheet after a pane had it, not from a WinForms pane
    /// either. Its own key F6, from part to part of its window, does the whole of it, so this presses F6 until the
    /// sheet has the focus.
    fn leave(&self, window: HWND) {
        if is_class(unsafe { GetAncestor(window, GA_ROOTOWNER) }, "XLMAIN") {
            self.leaving.set(Some((0, HWND::default())));
            self.leave_step(window, false);
        } else {
            self.move_focus(window);
        }
    }

    fn move_focus(&self, window: HWND) {
        self.site.ui_deactivate();
        let _ = unsafe { SetFocus(Some(GetAncestor(window, GA_ROOTOWNER))) };
    }

    /// `waited`: the program had time to answer the last press.
    fn leave_step(&self, window: HWND, waited: bool) {
        let Some((presses, last)) = self.leaving.get() else { return };
        let _ = unsafe { KillTimer(Some(window), LEAVE) };
        let focus = unsafe { GetFocus() };
        // At the sheet, or the person has gone to another program.
        if focus.is_invalid() || is_class(focus, "EXCEL7") {
            self.leaving.set(None);
            return;
        }
        // The keys did nothing, or went round without the sheet.
        if presses > 0 && focus == window && waited || presses == MOST_PRESSES {
            self.leaving.set(None);
            self.move_focus(window);
            return;
        }
        if focus == last && !waited {
            unsafe { SetTimer(Some(window), LEAVE, 50, None) };
            return;
        }
        self.leaving.set(Some((presses + 1, focus)));
        const SCAN: isize = 0x40 << 16 | 1;
        unsafe {
            let _ = PostMessageW(Some(focus), WM_KEYDOWN, WPARAM(VK_F6.0.into()), LPARAM(SCAN));
            let _ = PostMessageW(Some(focus), WM_KEYUP, WPARAM(VK_F6.0.into()), LPARAM(SCAN | 0xC000_0000));
            let _ = PostMessageW(Some(window), LEAVE_STEP, WPARAM(0), LPARAM(0));
        }
    }

    /// Whether the form takes this key, or leaves it to the program around it.
    pub fn wants(&self, message: &MSG) -> bool {
        const F1: usize = 0x70;
        const F24: usize = 0x87;
        message.hwnd == self.window.get()
            && matches!(message.message, WM_KEYDOWN | WM_KEYUP | WM_CHAR)
            && !(F1..=F24).contains(&message.wParam.0)
    }

    fn paint(&self, window: HWND) {
        let mut paint = PAINTSTRUCT::default();
        let surface = unsafe { BeginPaint(window, &mut paint) };
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(window, &mut client) };
        self.draw(surface, client);
        let _ = unsafe { EndPaint(window, &paint) };
    }

    /// The form in the upper left corner of `room`, and its ground around it.
    pub fn draw(&self, surface: HDC, room: RECT) {
        let dpi = self.dpi();
        let (mut wide, mut tall) = (0, 0);
        if let Ok(mut open) = self.open.try_borrow_mut()
            && let Some(open) = open.as_mut()
        {
            if let Ok(Some(scene)) = open.board.scene() {
                (open.scene, open.picture) = (Some(scene), None);
            }
            if open.picture.as_ref().is_none_or(|(of, _)| *of != dpi) {
                open.picture = open.scene.as_ref().and_then(|scene| {
                    let pixels = |points: u32| points.saturating_mul(dpi).div_ceil(72);
                    let mut picture = tiny_skia::Pixmap::new(pixels(scene.surface.width), pixels(scene.surface.height))?;
                    calcforms_pal_win::render_scene_to_pixmap(scene, &mut picture, &self.letters.table(scene));
                    // Windows wants blue first.
                    picture.data_mut().chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
                    Some((dpi, picture))
                });
            }
            if let Some((_, picture)) = &open.picture {
                (wide, tall) = (picture.width() as i32, picture.height() as i32);
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: wide,
                        // The first line is the upper one.
                        biHeight: -tall,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let bits = Some(picture.data().as_ptr().cast());
                unsafe { StretchDIBits(surface, room.left, room.top, wide, tall, 0, 0, wide, tall, bits, &info, DIB_RGB_COLORS, SRCCOPY) };
            }
        }
        let ground = Look::default().ground;
        let brush = unsafe { CreateSolidBrush(COLORREF(ground.swap_bytes() >> 8)) };
        let right = RECT { left: room.left + wide, ..room };
        let below = RECT { top: room.top + tall, right: (room.left + wide).min(room.right), ..room };
        for rest in [right, below] {
            if rest.left < rest.right && rest.top < rest.bottom {
                unsafe { FillRect(surface, &rest, brush) };
            }
        }
        let _ = unsafe { DeleteObject(brush.into()) };
    }

    fn message(self: &Rc<Self>, window: HWND, message: u32, first: WPARAM, second: LPARAM) -> Option<LRESULT> {
        let (x, y) = (low(second.0), high(second.0));
        match message {
            WM_PAINT => self.paint(window),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_SIZE | WM_DPICHANGED_AFTERPARENT => {
                self.tell_room();
                self.draw_anew();
            }
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_ACTIVATE as isize)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let _ = unsafe { SetFocus(Some(window)) };
                unsafe { SetCapture(window) };
                let button = match message {
                    WM_RBUTTONDOWN => 2,
                    WM_MBUTTONDOWN => 4,
                    _ => 1,
                };
                self.mouse(if message == WM_LBUTTONDBLCLK { "dblclick" } else { "mousedown" }, x, y, button);
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                self.stop_repeats();
                let _ = unsafe { ReleaseCapture() };
                let button = match message {
                    WM_RBUTTONUP => 2,
                    WM_MBUTTONUP => 4,
                    _ => 1,
                };
                self.mouse("mouseup", x, y, button);
            }
            WM_MOUSEMOVE => {
                let mut leave =
                    TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut leave) };
                // MK_LBUTTON and MK_RBUTTON are 1 and 2, MK_MBUTTON is 16.
                let buttons = (first.0 & 3 | (first.0 & 16) >> 2) as i16;
                self.mouse("mousemove", x, y, buttons);
            }
            WM_MOUSELEAVE => self.input(|board| board.mouse("mousemove", -1, -1, 0, 0)),
            WM_CAPTURECHANGED => self.stop_repeats(),
            LEAVE_STEP => self.leave_step(window, false),
            WM_TIMER if first.0 == LEAVE => self.leave_step(window, true),
            WM_TIMER if first.0 == REPEAT => {
                let delay = self.repeats.get();
                if delay > 0 {
                    unsafe { SetTimer(Some(window), REPEAT, delay, None) };
                    let (x, y) = self.held.get();
                    self.input(|board| board.mouse("repeat", x, y, 1, 0));
                }
            }
            WM_MOUSEWHEEL => {
                let mut at = windows::Win32::Foundation::POINT { x, y };
                let _ = unsafe { ScreenToClient(window, &mut at) };
                let points = 72.0 / f64::from(self.dpi());
                let (x, y) = (f64::from(at.x) * points, f64::from(at.y) * points);
                let rows = if high(first.0 as isize) < 0 { 3 } else { -3 };
                self.input(|board| match board.control_at(x, y) {
                    Some(id) => board.scroll(&id, rows).map(|()| Vec::new()),
                    None => Ok(Vec::new()),
                });
            }
            WM_KEYDOWN => {
                let (code, shift) = (first.0 as i16, shift_state());
                let mut leaves = false;
                self.input(|board| {
                    if code == VK_ESCAPE.0 as i16 && !board.list_open()? {
                        leaves = true;
                        return Ok(Vec::new());
                    }
                    if code == V && shift & 6 == 2 {
                        board.clipboard(&calcforms_pal_win::read_clipboard_text().unwrap_or_default())?;
                    }
                    board.key("keydown", code, shift)
                });
                if leaves {
                    self.leave(window);
                }
            }
            WM_KEYUP => self.input(|board| board.key("keyup", first.0 as i16, shift_state())),
            WM_CHAR => {
                // A character beyond the first 65,536 comes in two halves, which no control here takes yet.
                if let Some(letter) = char::from_u32(first.0 as u32).filter(|letter| !letter.is_control()) {
                    self.input(|board| board.character(letter.encode_utf8(&mut [0; 4])));
                }
            }
            WM_GETDLGCODE => return Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS | DLGC_WANTTAB) as isize)),
            WM_SETFOCUS => {
                self.site.focused(true);
                let last = self.last_focus.borrow_mut().take();
                self.input(|board| match last {
                    Some(id) => board.focus(&id),
                    None => board.focus_beside(None, true),
                });
            }
            WM_KILLFOCUS => {
                self.stop_repeats();
                self.input(|board| {
                    if let Some(id) = board.focused()? {
                        *self.last_focus.borrow_mut() = Some(id);
                    }
                    board.leave()
                });
                self.site.focused(false);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let made = unsafe { &*(second.0 as *const CREATESTRUCTW) };
        let pane = made.lpCreateParams.cast::<Pane>();
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, pane as isize) };
        unsafe { &*pane }.window.set(window);
    }
    let own = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Pane;
    if own.is_null() {
        return unsafe { DefWindowProcW(window, message, first, second) };
    }
    if message == WM_NCDESTROY {
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
        // The window held one reference. When it was the last, the form's own code runs as it goes.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let pane = unsafe { Rc::from_raw(own) };
            pane.window.set(HWND::default());
        }));
        return unsafe { DefWindowProcW(window, message, first, second) };
    }
    // The owner can close the pane in an answer, so it is held for the message.
    unsafe { Rc::increment_strong_count(own) };
    let pane = unsafe { Rc::from_raw(own) };
    // A fault must not go through Windows into the program around it.
    let taken = catch_unwind(AssertUnwindSafe(|| pane.message(window, message, first, second)));
    taken.ok().flatten().unwrap_or_else(|| unsafe { DefWindowProcW(window, message, first, second) })
}
