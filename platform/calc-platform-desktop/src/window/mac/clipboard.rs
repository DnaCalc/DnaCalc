//! What is on the Mac's clipboard, for a macro's `MSForms.DataObject` and for the page (`view.rs`).
use objc2_app_kit::{NSPasteboard, NSPasteboardType, NSPasteboardTypeHTML, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// The text on the clipboard, if it has one.
pub fn text() -> Option<String> {
    // SAFETY: AppKit's own constant.
    held(unsafe { NSPasteboardTypeString })
}

/// The HTML on the clipboard, if it has any.
pub(super) fn html() -> Option<String> {
    // SAFETY: AppKit's own constant.
    held(unsafe { NSPasteboardTypeHTML })
}

fn held(kind: &NSPasteboardType) -> Option<String> {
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
