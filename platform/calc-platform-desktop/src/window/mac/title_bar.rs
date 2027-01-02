//! The window without the system's title bar: the page reaches the top edge and draws the bar (`title-bar.js` of the desktop
//! program), as on Windows. The red, yellow and green buttons stay the system's own and stand in it, so they work while the
//! page starts, is busy or has crashed.
use super::{main_thread, shell::Shell};
use crate::start_look::StartLook;
use objc2_app_kit::{
    NSApplication, NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSWindow, NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSUserDefaults, ns_string};

/// The bar's height in the page's pixels. The page's style has the same (`data-dna-own-bar` in its `workbook.css`).
const HEIGHT: f64 = 40.0;
/// Where the red button begins, and the room after the green one.
const START: f64 = 14.0;
const AFTER: f64 = 10.0;

const BUTTONS: [NSWindowButton; 3] = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];

fn has_own_bar(window: &NSWindow) -> bool {
    window.titlebarAppearsTransparent()
}

fn full_screen(window: &NSWindow) -> bool {
    window.styleMask().contains(NSWindowStyleMask::FullScreen)
}

/// Puts the three buttons in the middle of the page's bar. AppKit has them higher, in a bar of its own height, and puts them
/// back when the window changes. In full screen they are the system's.
pub(super) fn place(window: &NSWindow) {
    if !has_own_bar(window) || full_screen(window) {
        return;
    }
    let buttons = BUTTONS.map(|button| window.standardWindowButton(button));
    let [Some(close), Some(small), _] = &buttons else { return };
    // SAFETY: a view asks its window for the one that holds it.
    let Some(bar) = (unsafe { close.superview() }) else { return };
    // SAFETY: as above.
    let Some(holder) = (unsafe { bar.superview() }) else { return };
    let mut frame = holder.frame();
    let middle = (HEIGHT - close.frame().size.height) / 2.0;
    let top = window.frame().size.height - HEIGHT;
    if frame.size.height == HEIGHT && frame.origin.y == top && close.frame().origin == NSPoint::new(START, middle) {
        return;
    }
    frame.size.height = HEIGHT;
    frame.origin.y = top;
    holder.setFrame(frame);
    bar.setFrame(holder.bounds());
    let step = small.frame().origin.x - close.frame().origin.x;
    for (at, button) in buttons.iter().flatten().enumerate() {
        button.setFrameOrigin(NSPoint::new(START + step * at as f64, middle));
    }
}

impl Shell {
    /// The page draws the window's title bar, in place of the system's. Call it before the window shows.
    pub fn draw_title_bar(&self, look: &StartLook) -> Result<(), String> {
        let window = &self.window;
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::FullSizeContentView);
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        let [red, green, blue] = look.ground.map(|part| f64::from(part) / 255.0);
        window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0)));
        place(window);
        Ok(())
    }

    /// What the page says of its bar. Whether it was understood.
    pub fn title_bar(&self, message: &str) -> bool {
        match message {
            "drag" => self.drag(),
            "size" => self.double_click(),
            _ => return message.starts_with("here "),
        }
        true
    }

    /// Whether the person works in this window, for the page's bar: `None` while the system draws the bar.
    pub fn title_bar_active(&self) -> Option<bool> {
        has_own_bar(&self.window).then(|| self.window.isMainWindow() || self.window.isKeyWindow())
    }

    /// The room that the three buttons take at the start of the page's bar.
    pub fn title_bar_room(&self) -> i32 {
        place(&self.window);
        if full_screen(&self.window) {
            return 0;
        }
        self.window.standardWindowButton(NSWindowButton::ZoomButton)
            .map_or(0, |last| (last.frame().origin.x + last.frame().size.width + AFTER).ceil() as i32)
    }

    /// The window goes with the mouse. The page's word comes a moment after the event that it is about.
    fn drag(&self) {
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            return;
        }
        let event = NSApplication::sharedApplication(main_thread()).currentEvent()
            .filter(|event| matches!(event.r#type(), NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged))
            .or_else(|| NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                NSEventType::LeftMouseDown, self.window.mouseLocationOutsideOfEventStream(), NSEventModifierFlags::empty(), 0.0,
                self.window.windowNumber(), None, 0, 1, 1.0,
            ));
        if let Some(event) = event {
            self.window.performWindowDragWithEvent(&event);
        }
    }

    /// A double click does what the person chose in System Settings, Desktop & Dock.
    fn double_click(&self) {
        let chosen = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleActionOnDoubleClick"));
        match chosen.map(|chosen| chosen.to_string()).as_deref() {
            Some("None") => {}
            Some("Minimize") => self.window.performMiniaturize(None),
            _ => self.window.performZoom(None),
        }
    }
}
