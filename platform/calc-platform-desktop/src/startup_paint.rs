//! Compare a local WebView2 test page with the pixels on the interactive desktop.
//!
//! The test page is the picture that the window shows already (`start_look.rs`), with a bar below it that only the
//! browser draws. The check costs a page load, so an answer is kept in the browser's profile and holds until the
//! browser, a display adapter or its driver is another ([`remembered`]).

use crate::shell::{client_size, pump_pending};
use crate::start_look::{StartLook, place};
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
    sync_parent: impl Fn(),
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

fn observe(parent: HWND, look: &StartLook, ready: &Cell<Option<f64>>, sync_parent: &impl Fn()) -> Paint {
    let deadline = Instant::now() + PROBE_LIMIT;
    let mut missing_since = None;
    loop {
        pump_pending();
        if unsafe { IsWindow(parent) } == 0 {
            return Paint::WindowClosed;
        }
        sync_parent();
        if let Some(scale) = ready.get() {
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
    // The bar, in its filled part and in its other one.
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
        Some(matches_rgb(pixels[0], look.accent) && matches_rgb(pixels[1], look.track()))
    }
}

fn matches_rgb(color: u32, expected: [u8; 3]) -> bool {
    expected
        .into_iter()
        .enumerate()
        .all(|(index, channel)| ((color >> (index * 8)) as u8).abs_diff(channel) <= 15)
}

/// How the browser of a profile gets its picture onto the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Works {
    AsItIs,
    /// Only with `--disable-gpu`.
    InSoftware,
}

const FILE: &str = "dna-start-paint";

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
