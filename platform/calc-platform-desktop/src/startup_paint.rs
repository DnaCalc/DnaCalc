//! Compare a local WebView2 test page with the pixels on the interactive desktop.
//!
//! The test page is the picture that the window shows already (`start_look.rs`), except that its bar is filled at the
//! right and the window's at the left. The check costs a page load, so an answer is kept in the browser's profile and holds until the
//! browser, a display adapter or its driver is another ([`remembered`]).

use crate::shell::{client_size, pump_pending};
use crate::start_look::{Rgb, StartLook, place};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    ptr::{null, null_mut},
    rc::Rc,
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use webview2_com::{CoTaskMemPWSTR, WebMessageReceivedEventHandler, take_pwstr};
use windows::core::PWSTR;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{CLR_INVALID, ClientToScreen, GetDC, GetPixel, ReleaseDC},
    System::{
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::{IsChild, IsWindow, IsWindowVisible, WindowFromPoint},
};

const PAINT_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_LIMIT: Duration = Duration::from_secs(4);

// Added to the start picture (`StartLook::page`). The native bridge is installed after startup.
const SCRIPT: &str = r#"<script>
chrome.webview.postMessage('ready:' + devicePixelRatio);
try {
  const gl = document.createElement('canvas').getContext('webgl');
  const info = gl?.getExtension('WEBGL_debug_renderer_info');
  const gpu = gl && gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
  chrome.webview.postMessage('gpu:' + (gpu || 'unavailable'));
} catch {
  chrome.webview.postMessage('gpu:unavailable');
}
</script>"#;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Paint {
    Presented,
    Missing,
    Unobservable,
    RendererUnconfirmed,
    WindowClosed,
}

pub(super) fn check(
    view: &ICoreWebView2,
    parent: HWND,
    look: &StartLook,
    // Whether the browser shows yet.
    sync_parent: impl Fn() -> bool,
) -> Result<Paint, String> {
    let ready = Rc::new(Cell::new(None));
    let gpu = Rc::new(RefCell::new(None));
    let mut token = 0;
    let handler = WebMessageReceivedEventHandler::create(Box::new({
        let ready = ready.clone();
        let gpu = gpu.clone();
        move |_, args| {
            if let Some(args) = args {
                let mut message = PWSTR::null();
                unsafe { args.TryGetWebMessageAsString(&mut message) }?;
                let message = take_pwstr(message);
                if let Some(scale) = message.strip_prefix("ready:") {
                    ready.set(scale.parse().ok());
                } else if let Some(name) = message.strip_prefix("gpu:") {
                    *gpu.borrow_mut() = Some(name.to_owned());
                }
            }
            Ok(())
        }
    }));
    unsafe { view.add_WebMessageReceived(&handler, &mut token) }.map_err(|e| e.to_string())?;
    let html = CoTaskMemPWSTR::from(format!("{}{SCRIPT}", look.page()).as_str());
    let result = unsafe { view.NavigateToString(*html.as_ref().as_pcwstr()) }
        .map(|()| observe(parent, look, &ready, &sync_parent))
        .map_err(|e| e.to_string());
    let removed = unsafe { view.remove_WebMessageReceived(token) };
    eprintln!(
        "WebView2 startup paint: {result:?}, WebGL renderer: {:?}",
        gpu.borrow().as_deref().unwrap_or("unavailable")
    );
    removed.map_err(|e| e.to_string())?;
    result
}

fn observe(parent: HWND, look: &StartLook, ready: &Cell<Option<f64>>, sync_parent: &impl Fn() -> bool) -> Paint {
    let deadline = Instant::now() + PROBE_LIMIT;
    let mut missing_since = None;
    loop {
        pump_pending();
        if unsafe { IsWindow(parent) } == 0 {
            return Paint::WindowClosed;
        }
        if let (true, Some(scale)) = (sync_parent(), ready.get()) {
            // A hidden window (a COM-started program, dc-4ov5z) shows no pixels to compare.
            if !on_input_desktop() || unsafe { IsWindowVisible(parent) } == 0 {
                return Paint::Unobservable;
            }
            match screen_paint(parent, look, scale) {
                Some(true) => return Paint::Presented,
                Some(false) => {
                    if missing_since.get_or_insert_with(Instant::now).elapsed() >= PAINT_TIMEOUT {
                        return Paint::Missing;
                    }
                }
                None => missing_since = None,
            }
        }
        if Instant::now() >= deadline {
            return if ready.get().is_some() {
                Paint::Unobservable
            } else {
                Paint::RendererUnconfirmed
            };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn on_input_desktop() -> bool {
    let mut active = 0i32;
    unsafe {
        GetUserObjectInformationW(
            GetThreadDesktop(GetCurrentThreadId()),
            UOI_IO,
            (&raw mut active).cast(),
            std::mem::size_of_val(&active) as u32,
            null_mut(),
        ) != 0
            && active != 0
    }
}

/// None means the pixels cannot be attributed to this view (for example, a covered window).
fn screen_paint(parent: HWND, look: &StartLook, scale: f64) -> Option<bool> {
    if unsafe { IsWindowVisible(parent) } == 0 {
        return None;
    }
    let (width, height) = client_size(parent)?;
    if width < 32 || height < 32 {
        return None;
    }
    // The bar, in its empty part and in its filled one.
    let px = |length: i32| (f64::from(length) * scale).round() as i32;
    let y = height / 2 + px(place::BAR_TOP + place::BAR_HEIGHT / 2);
    let aside = px(place::BAR_WIDTH * 3 / 10);
    let mut points = [width / 2 - aside, width / 2 + aside].map(|x| POINT { x, y });
    for point in &mut points {
        if unsafe { ClientToScreen(parent, point) } == 0 {
            return None;
        }
        let hit = unsafe { WindowFromPoint(*point) };
        if hit != parent && unsafe { IsChild(parent, hit) } == 0 {
            return None;
        }
    }
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let pixels = points.map(|p| GetPixel(dc, p.x, p.y));
        ReleaseDC(null_mut(), dc);
        if pixels.contains(&CLR_INVALID) {
            return None;
        }
        Some(shows_bar(pixels, look))
    }
}

/// Whether two pixels of the screen are the bar of the test page: empty at the left and filled at the right. Each has to be nearer to its own
/// color than to the picture's others. The colors themselves come out different where the display has a color profile of
/// its own: on the PC of dc-yzv7z the browser's (49, 137, 149) is (67, 138, 148) on the screen.
fn shows_bar(pixels: [u32; 2], look: &StartLook) -> bool {
    let (filled, track) = (look.accent, look.track());
    let is = |pixel: u32, wanted: Rgb| {
        let distance = |color: Rgb| -> i32 {
            (0..3).map(|at| (i32::from((pixel >> (at * 8)) as u8) - i32::from(color[at])).pow(2)).sum()
        };
        [filled, track, look.ground].into_iter().filter(|color| *color != wanted).all(|other| distance(wanted) < distance(other))
    };
    is(pixels[0], track) && is(pixels[1], filled)
}

/// How the browser of a profile gets its picture onto the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Works {
    AsItIs,
    /// Only with `--disable-gpu`.
    InSoftware,
}

/// Its name was `dna-start-paint` until 27 December 2026. Those answers don't count: some say "in software" only because
/// the display had a color profile.
const FILE: &str = "dna-start-screen";

/// What an earlier check found out about this browser on this machine's display adapters.
pub(super) fn remembered(profile: &Path) -> Option<Works> {
    let text = std::fs::read_to_string(profile.join(FILE)).ok()?;
    let (works, machine) = text.split_once('\n')?;
    if machine != self::machine() {
        return None;
    }
    match works {
        "as it is" => Some(Works::AsItIs),
        "in software" => Some(Works::InSoftware),
        _ => None,
    }
}

pub(super) fn remember(profile: &Path, works: Works) {
    let works = match works {
        Works::AsItIs => "as it is",
        Works::InSoftware => "in software",
    };
    if let Err(why) = std::fs::write(profile.join(FILE), format!("{works}\n{}", machine())) {
        eprintln!("WebView2 startup paint: the next start checks again: {why}");
    }
}

/// The browser's version and the display adapters in use with their drivers' versions, one to a line. A session over
/// Remote Desktop has an adapter of its own.
fn machine() -> String {
    use windows_sys::Win32::{
        Graphics::Gdi::{DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICEW, EnumDisplayDevicesW},
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
    };
    let text = |wide: &[u16]| {
        String::from_utf16_lossy(&wide[..wide.iter().position(|c| *c == 0).unwrap_or(wide.len())])
    };
    let mut lines = vec![crate::runtime_version().unwrap_or_default()];
    for at in 0.. {
        let mut device: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(null(), at, &mut device, 0) } == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
            continue;
        }
        let key = text(&device.DeviceKey);
        let mut driver = [0u16; 128];
        const MACHINE: &str = r"\Registry\Machine\";
        if key.get(..MACHINE.len()).is_some_and(|start| start.eq_ignore_ascii_case(MACHINE)) {
            let key: Vec<u16> = key[MACHINE.len()..].encode_utf16().chain(Some(0)).collect();
            let mut size = std::mem::size_of_val(&driver) as u32;
            unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    key.as_ptr(),
                    windows_sys::core::w!("DriverVersion"),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    driver.as_mut_ptr().cast(),
                    &mut size,
                )
            };
        }
        let line = format!("{} {}", text(&device.DeviceString), text(&driver));
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: pixels as Windows gives them.
    #[test]
    fn the_bar_is_known_by_colors_that_a_display_changed() {
        let pixel = |[r, g, b]: Rgb| u32::from_le_bytes([r, g, b, 0]);
        for dark in [false, true] {
            let look = StartLook::first("DNA Calc", dark);
            let shows = |left, right| shows_bar([pixel(left), pixel(right)], &look);
            assert!(shows(look.track(), look.accent));
            // Nothing drawn: the window's own picture, whose bar is filled at the left; black or white; one color over all.
            assert!(!shows(look.accent, look.track()));
            for nothing in [look.ground, [0; 3], [255; 3], look.accent, look.track()] {
                assert!(!shows(nothing, nothing), "{nothing:?}");
            }
        }
        let light = StartLook::first("DNA Calc", false);
        assert!(shows_bar([pixel([220, 222, 223]), pixel([67, 138, 148])], &light));
    }

    /// Native-only: the answer is kept in a file, and holds for the browser and the display adapters it was found with.
    #[test]
    fn a_check_is_not_repeated_on_the_same_machine() {
        let profile = std::env::temp_dir().join(format!("dnacalc-start-paint-{}", std::process::id()));
        std::fs::create_dir_all(&profile).unwrap();
        assert_eq!(remembered(&profile), None);
        for works in [Works::AsItIs, Works::InSoftware] {
            remember(&profile, works);
            assert_eq!(remembered(&profile), Some(works));
        }
        let file = profile.join(FILE);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("{text} of another version")).unwrap();
        assert_eq!(remembered(&profile), None);
        std::fs::remove_dir_all(&profile).unwrap();
    }
}
