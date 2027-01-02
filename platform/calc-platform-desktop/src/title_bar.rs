//! The window without Windows' own title bar: the page reaches the top edge and draws the bar ([`crate::Shell::draw_title_bar`],
//! dc-c6lku). What can't wait for a page stays here, in a window of its own over the page: minimize, maximize and close, and
//! the edge that makes the window higher. They work while the page starts, is busy or has crashed.
//!
//! Until the page says that its bar is there, this window is the whole bar, and drags.
use crate::start_look::Rgb;
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, ReleaseCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON, VK_RBUTTON,
        },
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::*,
    },
};
use windows_sys::core::w;

/// The bar's measures in the page's pixels. The page's style has the same (`data-dna-own-bar` in its `workbook.css`).
const HEIGHT: i32 = 40;
const BUTTON: i32 = 46;
/// The edge that makes the window higher. Nothing of the page's bar reaches it.
const EDGE: i32 = 5;
/// How far a corner reaches along the edge.
const CORNER: i32 = 16;
const GLYPH: i32 = 10;

/// Opens the system menu at the place in `lParam`, outside the handler that asked for it.
const WM_OPEN_MENU: u32 = WM_APP + 0x51;
/// Makes the window large, or small again, outside the handler that asked for it.
const WM_SWITCH_SIZE: u32 = WM_APP + 0x52;
const CLASS: windows_sys::core::PCWSTR = w!("DnaCalcTitleBar");

/// From the left, as on every window.
const BUTTONS: [u32; 3] = [HTMINBUTTON, HTMAXBUTTON, HTCLOSE];

pub(crate) struct TitleBar {
    root: HWND,
    window: HWND,
    ground: Cell<Rgb>,
    ink: Cell<Rgb>,
    /// The page has no bar: this window shows one.
    whole: Cell<bool>,
    active: Cell<bool>,
    under_mouse: Cell<Option<u32>>,
    pressed: Cell<Option<u32>>,
}

/// What is at a place of the bar: one of Windows' `HT` numbers.
fn hit(x: i32, y: i32, width: i32, dpi: i32, resizes: bool) -> u32 {
    let px = |length: i32| length * dpi / 96;
    if resizes && y < px(EDGE) {
        return match x {
            x if x < px(CORNER) => HTTOPLEFT,
            x if x >= width - px(CORNER) => HTTOPRIGHT,
            _ => HTTOP,
        };
    }
    let from_right = (width - 1 - x).max(0) / px(BUTTON);
    BUTTONS.iter().rev().nth(from_right as usize).copied().unwrap_or(HTCAPTION)
}

/// `part` of 100 of `ink` on `ground`.
fn mixed(ground: Rgb, ink: Rgb, part: u32) -> Rgb {
    std::array::from_fn(|i| ((u32::from(ground[i]) * (100 - part) + u32::from(ink[i]) * part) / 100) as u8)
}

fn color_of([r, g, b]: Rgb) -> COLORREF {
    u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16
}

fn read_color(word: &str) -> Option<Rgb> {
    let number = u32::from_str_radix(word.strip_prefix('#').filter(|word| word.len() == 6)?, 16).ok()?;
    let [_, r, g, b] = number.to_be_bytes();
    Some([r, g, b])
}

/// The place in `lParam`, which two screens can make negative.
fn place_in(l: LPARAM) -> POINT {
    POINT { x: i32::from(l as i16), y: i32::from((l >> 16) as i16) }
}

fn place_as(at: POINT) -> LPARAM {
    (((at.y as u32 & 0xFFFF) << 16) | (at.x as u32 & 0xFFFF)) as LPARAM
}

impl TitleBar {
    /// Takes Windows' title bar from `root` and puts this one over its inside. The caller keeps the box for as long as
    /// the window lives, and ends with [`Self::forget`].
    pub(crate) fn over(root: HWND, ground: Rgb, ink: Rgb) -> Result<Box<Self>, String> {
        let window = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(bar_window);
            class.hInstance = instance;
            class.lpszClassName = CLASS;
            class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            // A second window finds the class registered; any other failure shows at once below.
            RegisterClassW(&class);
            let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS;
            CreateWindowExW(0, CLASS, std::ptr::null(), style, 0, 0, 0, 0, root, std::ptr::null_mut(), instance, std::ptr::null())
        };
        if window.is_null() {
            return Err(format!("the title bar: {}", std::io::Error::last_os_error()));
        }
        let bar = Box::new(Self {
            root,
            window,
            ground: Cell::new(ground),
            ink: Cell::new(ink),
            whole: Cell::new(true),
            active: Cell::new(false),
            under_mouse: Cell::default(),
            pressed: Cell::default(),
        });
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, (&raw const *bar) as _) };
        Ok(bar)
    }

    pub(crate) fn forget(&self) {
        unsafe { SetWindowLongPtrW(self.window, GWLP_USERDATA, 0) };
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.root) as i32 }
    }

    fn maximized(&self) -> bool {
        unsafe { IsZoomed(self.root) != 0 }
    }

    /// Over the top of the window, which has another size now. Only the edge and the buttons cover a page that has its bar.
    pub(crate) fn place(&self) {
        let Some((width, _)) = crate::shell::client_size(self.root) else { return };
        let px = |length: i32| length * self.dpi() / 96;
        let height = px(HEIGHT);
        unsafe {
            let region = if self.whole.get() {
                std::ptr::null_mut()
            } else {
                let region = CreateRectRgn(width - px(BUTTON) * 3, 0, width, height);
                if !self.maximized() {
                    let edge = CreateRectRgn(0, 0, width, px(EDGE));
                    CombineRgn(region, region, edge, RGN_OR);
                    DeleteObject(edge);
                }
                region
            };
            // The region is the window's own from here on.
            SetWindowRgn(self.window, region, 1);
            SetWindowPos(self.window, HWND_TOP, 0, 0, width, height, SWP_NOACTIVATE);
        }
        self.draw_again();
    }

    fn draw_again(&self) {
        unsafe { InvalidateRect(self.window, std::ptr::null(), 0) };
    }

    /// Whether the person works in the window.
    pub(crate) fn is_active(&self) -> bool {
        self.active.get()
    }

    pub(crate) fn set_active(&self, active: bool) {
        if self.active.replace(active) != active {
            self.draw_again();
        }
    }

    /// The page is gone: this window is the whole bar again.
    pub(crate) fn stand_in(&self) {
        if !self.whole.replace(true) {
            self.place();
        }
    }

    /// What the page says of its bar (`title-bar.js` of the desktop program). Whether it was understood.
    pub(crate) fn hear(&self, message: &str) -> bool {
        let mut words = message.split(' ');
        match (words.next(), words.next(), words.next()) {
            // The page's bar is there, in these colors.
            (Some("here"), Some(ground), Some(ink)) => {
                let (Some(ground), Some(ink)) = (read_color(ground), read_color(ink)) else { return false };
                self.ground.set(ground);
                self.ink.set(ink);
                self.whole.set(false);
                self.place();
            }
            (Some("drag"), None, None) => self.drag(),
            // The page asks at the second press of a double click. The button is still down then and the page holds the
            // mouse: a WM_SYSCOMMAND of that moment did nothing in the trials on Windows.
            (Some("size"), None, None) => unsafe {
                PostMessageW(self.window, WM_SWITCH_SIZE, 0, 0);
            },
            // At the left end below the bar, where Alt+Space opens it.
            (Some("menu"), None, None) => self.ask_menu(POINT { x: 0, y: HEIGHT * self.dpi() / 96 }),
            (Some("menu"), Some(x), Some(y)) => {
                let (Ok(x), Ok(y)) = (x.parse(), y.parse()) else { return false };
                self.ask_menu(POINT { x, y });
            }
            _ => return false,
        }
        true
    }

    /// Moves the window with the mouse, as if its press had been on Windows' title bar.
    fn drag(&self) {
        let mut at = POINT { x: 0, y: 0 };
        unsafe {
            // The press took a moment to come here. Without the button the window would stick to the mouse.
            let main = if GetSystemMetrics(SM_SWAPBUTTON) == 0 { VK_LBUTTON } else { VK_RBUTTON };
            if GetAsyncKeyState(i32::from(main)) >= 0 {
                return;
            }
            GetCursorPos(&mut at);
            ReleaseCapture();
            PostMessageW(self.root, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, place_as(at));
        }
    }

    fn command(&self, button: u32) {
        let command = match button {
            HTMINBUTTON => SC_MINIMIZE,
            HTMAXBUTTON if self.maximized() => SC_RESTORE,
            HTMAXBUTTON => SC_MAXIMIZE,
            _ => SC_CLOSE,
        };
        unsafe { PostMessageW(self.root, WM_SYSCOMMAND, command as WPARAM, 0) };
    }

    /// `at` is a place in the window.
    fn ask_menu(&self, mut at: POINT) {
        unsafe {
            ClientToScreen(self.root, &mut at);
            PostMessageW(self.window, WM_OPEN_MENU, 0, place_as(at));
        }
    }

    fn open_menu(&self, at: POINT) {
        unsafe {
            let menu = GetSystemMenu(self.root, 0);
            if menu.is_null() {
                return;
            }
            let large = self.maximized();
            for (command, usable) in [(SC_RESTORE, large), (SC_MOVE, !large), (SC_SIZE, !large), (SC_MINIMIZE, true), (SC_MAXIMIZE, !large)] {
                EnableMenuItem(menu, command, MF_BYCOMMAND | if usable { MF_ENABLED } else { MF_GRAYED });
            }
            SetMenuDefaultItem(menu, SC_CLOSE, 0);
            // Otherwise a press beside the menu would not close it.
            SetForegroundWindow(self.root);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, self.root, std::ptr::null());
            if chosen != 0 {
                PostMessageW(self.root, WM_SYSCOMMAND, chosen as WPARAM, 0);
            }
        }
    }

    fn paint(&self) {
        let Some((width, height)) = crate::shell::client_size(self.window) else { return };
        let px = |length: i32| length * self.dpi() / 96;
        unsafe {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let screen = BeginPaint(self.window, &mut paint);
            if screen.is_null() {
                return;
            }
            // Drawn aside first, so that nothing flickers.
            let dc = CreateCompatibleDC(screen);
            let picture = CreateCompatibleBitmap(screen, width, height);
            let before = SelectObject(dc, picture);
            let fill = |left, right, color| {
                let brush = CreateSolidBrush(color_of(color));
                FillRect(dc, &RECT { left, top: 0, right, bottom: height }, brush);
                DeleteObject(brush);
            };
            let (ground, ink) = (self.ground.get(), self.ink.get());
            fill(0, width, ground);
            let font = glyphs(dc, px(GLYPH));
            let font_before = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            for (at, button) in BUTTONS.into_iter().enumerate() {
                let left = width - px(BUTTON) * (3 - at as i32);
                let over = self.under_mouse.get() == Some(button);
                let down = over && self.pressed.get() == Some(button);
                let (back, glyph) = match (button, over) {
                    (HTCLOSE, true) => (if down { [0xA6, 0x25, 0x18] } else { [0xC4, 0x2B, 0x1C] }, [0xFF; 3]),
                    (_, true) => (mixed(ground, ink, if down { 24 } else { 16 }), ink),
                    (_, false) => (ground, if self.active.get() { ink } else { mixed(ground, ink, 60) }),
                };
                if over {
                    fill(left, left + px(BUTTON), back);
                }
                let sign: u16 = match button {
                    HTMINBUTTON => 0xE921,
                    HTMAXBUTTON if self.maximized() => 0xE923,
                    HTMAXBUTTON => 0xE922,
                    _ => 0xE8BB,
                };
                SetTextColor(dc, color_of(glyph));
                let mut room = RECT { left, top: 0, right: left + px(BUTTON), bottom: height };
                DrawTextW(dc, &sign, 1, &mut room, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }
            BitBlt(screen, 0, 0, width, height, dc, 0, 0, SRCCOPY);
            SelectObject(dc, font_before);
            DeleteObject(font);
            SelectObject(dc, before);
            DeleteObject(picture);
            DeleteDC(dc);
            EndPaint(self.window, &paint);
        }
    }

    fn mouse_over(&self, button: Option<u32>) {
        if self.under_mouse.replace(button) != button {
            self.draw_again();
        }
    }

    /// The bar's own answer to a message, if it has one.
    fn answer(&self, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let button = Some(w as u32).filter(|part| BUTTONS.contains(part));
        match message {
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some(1),
            WM_NCHITTEST => {
                let mut at = place_in(l);
                unsafe { ScreenToClient(self.window, &mut at) };
                let (width, _) = crate::shell::client_size(self.window)?;
                // Windows 11 shows its snap layouts where this says "maximize".
                return Some(hit(at.x, at.y, width, self.dpi(), !self.maximized()) as LRESULT);
            }
            WM_NCMOUSEMOVE => {
                self.mouse_over(button);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: self.window,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut track) };
                return None;
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                self.pressed.set(None);
                self.mouse_over(None);
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                if button.is_some() {
                    self.pressed.set(button);
                    self.draw_again();
                } else {
                    unsafe { PostMessageW(self.root, message, w, l) };
                }
            }
            WM_NCLBUTTONUP => {
                let pressed = self.pressed.take();
                self.draw_again();
                if let Some(button) = button.filter(|_| pressed == button) {
                    self.command(button);
                }
            }
            WM_NCRBUTTONDOWN => {}
            WM_SWITCH_SIZE => unsafe {
                ReleaseCapture();
                ShowWindow(self.root, if self.maximized() { SW_RESTORE } else { SW_SHOWMAXIMIZED });
            },
            WM_NCRBUTTONUP | WM_OPEN_MENU => self.open_menu(place_in(l)),
            _ => return None,
        }
        Some(0)
    }

    /// Gives the window's inside the room of Windows' title bar: `WM_NCCALCSIZE`, whose `l` begins with the window's place.
    pub(crate) fn make_room(&self, w: WPARAM, l: LPARAM) -> LRESULT {
        let room = l as *mut RECT;
        unsafe {
            let whole = *room;
            let answer = DefWindowProcW(self.root, WM_NCCALCSIZE, w, l);
            if IsIconic(self.root) != 0 {
                return answer;
            }
            let room = &mut *room;
            room.top = whole.top;
            if self.maximized() {
                // A maximized window reaches over the edges of its screen by its frame.
                let dpi = self.dpi() as u32;
                room.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                leave_taskbar(whole, room);
            }
            answer
        }
    }
}

/// A taskbar that hides itself comes back when the mouse touches its edge of the screen: a maximized window leaves it two
/// pixels there.
fn leave_taskbar(window: RECT, room: &mut RECT) {
    unsafe {
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        if GetMonitorInfoW(MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST), &mut screen) == 0 {
            return;
        }
        let hides_at = |side: u32| {
            let mut bar: APPBARDATA = std::mem::zeroed();
            bar.cbSize = size_of::<APPBARDATA>() as u32;
            bar.uEdge = side;
            bar.rc = screen.rcMonitor;
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0
        };
        let all = screen.rcMonitor;
        if hides_at(ABE_TOP) {
            room.top = room.top.max(all.top + 2);
        }
        if hides_at(ABE_BOTTOM) {
            room.bottom = room.bottom.min(all.bottom - 2);
        }
        if hides_at(ABE_LEFT) {
            room.left = room.left.max(all.left + 2);
        }
        if hides_at(ABE_RIGHT) {
            room.right = room.right.min(all.right - 2);
        }
    }
}

/// Windows' own signs for the three buttons: Windows 11 has them in the first font, Windows 10 in the second.
unsafe fn glyphs(dc: HDC, size: i32) -> HFONT {
    let font = |name| unsafe {
        CreateFontW(
            -size, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, 0, name,
        )
    };
    unsafe {
        let wanted = font(w!("Segoe Fluent Icons"));
        let before = SelectObject(dc, wanted);
        let mut name = [0u16; 32];
        let length = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr()).max(1) as usize;
        SelectObject(dc, before);
        if name[..length - 1].iter().copied().eq("Segoe Fluent Icons".encode_utf16()) {
            return wanted;
        }
        DeleteObject(wanted);
        font(w!("Segoe MDL2 Assets"))
    }
}

unsafe extern "system" fn bar_window(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let bar = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TitleBar;
    let answer = if bar.is_null() { None } else { unsafe { &*bar }.answer(message, w, l) };
    answer.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, message, w, l) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shell, StartLook};

    /// Native-only: a program's window.
    #[test]
    fn each_part_of_the_bar_is_where_it_shows() {
        for dpi in [96, 144, 192] {
            let px = |length: i32| length * dpi / 96;
            let width = px(1000);
            let at = |x, y| hit(px(x), px(y), width, dpi, true);
            assert_eq!([at(500, 2), at(2, 2), at(998, 2)], [HTTOP, HTTOPLEFT, HTTOPRIGHT]);
            assert_eq!([at(500, 20), at(861, 20), at(0, 39)], [HTCAPTION; 3]);
            assert_eq!([at(862, 20), at(907, 20)], [HTMINBUTTON; 2]);
            assert_eq!([at(908, 20), at(953, 20)], [HTMAXBUTTON; 2]);
            assert_eq!([at(954, 20), at(999, 20)], [HTCLOSE; 2]);
            // A maximized window has no edge to drag, and its corner closes it.
            assert_eq!(hit(width - 1, 0, width, dpi, false), HTCLOSE);
        }
    }

    /// Native-only: a program's window. The page leaves the room that the buttons take.
    #[test]
    fn the_page_has_the_same_measures() {
        let style = include_str!("../../../apps/dna-calc-preview/web/css/workbook.css");
        let rule = format!(":root[data-dna-own-bar] {{ --dna-window-top: {HEIGHT}px; --dna-window-buttons: {}px; }}", 3 * BUTTON);
        assert!(style.contains(&rule), "{rule}");
    }

    /// Native-only: the page has the window up to its top edge, with the frame at the other sides, and the buttons over it.
    #[test]
    fn a_window_with_its_own_bar_has_no_other() {
        let shell = Shell::new("Title bar test").unwrap();
        let root = shell.hwnd() as HWND;
        shell.draw_title_bar(&StartLook::first("DNA Calc", false)).unwrap();
        shell.show(800, 600);
        let edges = || unsafe {
            let (mut window, mut top) = (std::mem::zeroed::<RECT>(), POINT { x: 0, y: 0 });
            GetWindowRect(root, &mut window);
            ClientToScreen(root, &mut top);
            (top.y - window.top, top.x - window.left)
        };
        assert_eq!(shell.client_size(), Some((800, 600)));
        let (above, beside) = edges();
        assert_eq!(above, 0);
        assert!(beside > 0, "the sides keep the edge that resizes the window");

        let bar = unsafe { FindWindowExW(root, std::ptr::null_mut(), CLASS, std::ptr::null()) };
        let dpi = unsafe { GetDpiForWindow(root) } as i32;
        let covers = |x: i32, y: i32| unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(bar, region);
            let covers = kind == RGN_ERROR || PtInRegion(region, x, y) != 0;
            DeleteObject(region);
            covers
        };
        let middle = HEIGHT * dpi / 192;
        assert!(covers(400, middle), "before the page has a bar");
        assert!(shell.title_bar("here #102030 #F0E0D0"));
        assert!(!covers(400, middle) && covers(400, 1) && covers(790, middle));
        for wrong in ["", "here", "here #102030", "here red blue", "menu 1", "menu a b", "close"] {
            assert!(!shell.title_bar(wrong), "{wrong:?}");
        }

        // The buttons do what they say.
        let press = |button: u32| {
            for message in [WM_NCMOUSEMOVE, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP] {
                unsafe { SendMessageW(bar, message, button as WPARAM, 0) };
            }
            shell.pump_for(std::time::Duration::from_millis(100));
        };
        press(HTMAXBUTTON);
        assert!(shell.placement().unwrap().maximized);
        assert!(!covers(400, 1), "a maximized window has no edge to drag");
        press(HTMAXBUTTON);
        assert!(!shell.placement().unwrap().maximized);
        assert_eq!((shell.client_size(), edges()), (Some((800, 600)), (0, beside)));
        // A double click on the page's bar asks for it while the page holds the mouse.
        for large in [true, false] {
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(root) };
            assert!(shell.title_bar("size"));
            shell.pump_for(std::time::Duration::from_millis(100));
            assert_eq!(shell.placement().unwrap().maximized, large);
        }
        press(HTMINBUTTON);
        assert_ne!(unsafe { IsIconic(root) }, 0);
        unsafe { ShowWindow(root, SW_RESTORE) };
        assert_eq!(shell.client_size(), Some((800, 600)));
        let asked = std::rc::Rc::new(Cell::new(0));
        let asks = asked.clone();
        shell.set_close_handler(Some(std::rc::Rc::new(move || {
            asks.set(asks.get() + 1);
            false
        })));
        press(HTCLOSE);
        assert_eq!(asked.get(), 1);
        // A press that ends elsewhere does nothing.
        unsafe {
            SendMessageW(bar, WM_NCLBUTTONDOWN, HTCLOSE as WPARAM, 0);
            SendMessageW(bar, WM_NCLBUTTONUP, HTMINBUTTON as WPARAM, 0);
        }
        shell.pump_for(std::time::Duration::from_millis(50));
        assert_eq!((asked.get(), unsafe { IsIconic(root) }), (1, 0));

        shell.title_bar_stands_in();
        assert!(covers(400, middle), "the page is gone");
    }
}
