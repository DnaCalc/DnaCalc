//! The text on the Mac's clipboard, for a macro's `MSForms.DataObject`. A page has its own way to the clipboard.
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// The text on the clipboard, if it has one.
pub fn text() -> Option<String> {
    // SAFETY: AppKit's own constant.
    let kind = unsafe { NSPasteboardTypeString };
    NSPasteboard::generalPasteboard().stringForType(kind).map(|text| text.to_string())
}

/// Puts `text` on the clipboard in place of all that is there.
pub fn set_text(text: &str) -> Result<(), String> {
    let clipboard = NSPasteboard::generalPasteboard();
    clipboard.clearContents();
    // SAFETY: AppKit's own constant.
    let kind = unsafe { NSPasteboardTypeString };
    clipboard.setString_forType(&NSString::from_str(text), kind).then_some(()).ok_or_else(|| "the clipboard did not take the text".into())
}
