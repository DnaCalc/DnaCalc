//! The page's view as AppKit's window holds it, and what WebKit leaves to the program: the clipboard and printing.
use super::{clipboard, main_thread, shell::Window};
use block2::{Block, RcBlock};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, ffi, msg_send,
    rc::Retained,
    runtime::{AnyObject, Imp, NSObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{NSPrintInfo, NSPrintOperation, NSView, NSWindow};
use objc2_foundation::NSSize;
use std::{cell::Cell, ffi::c_void, ptr::NonNull};
use wry::{
    WebViewExtMacOS,
    raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle},
};

struct Holder<'a>(&'a Window);

impl HasWindowHandle for Holder<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = self.0.contentView().ok_or(HandleError::Unavailable)?;
        let view = NonNull::from(&*view).cast();
        // SAFETY: the window keeps its content view while the handle is in use.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))) })
    }
}

/// WebKit shows a small Paste button of its own before a page may read what another program copied, and pastes nothing
/// until the person clicks that too. Its switch for this holds for every frame of the page, an add-in's too, so `page.js`
/// asks the program for the clipboard instead, and [`answer`] gives it to the program's own page alone.
pub(in crate::window) fn build(builder: wry::WebViewBuilder<'_>, window: &Window, _clipboard: Option<String>) -> wry::Result<wry::WebView> {
    let view = builder.with_initialization_script(include_str!("page.js")).build(&Holder(window))?;
    offer_printing(&view);
    Ok(view)
}

/// Answers `message` if `page.js` sent it, and says whether it did. The caller has checked that it comes from the program's
/// own page.
pub(in crate::window) fn answer(view: Option<&wry::WebView>, message: &str) -> bool {
    if let Some(number) = message.strip_prefix("mac:clipboard ") {
        if let (Some(view), Ok(number)) = (view, number.parse::<u32>()) {
            let held = serde_json::json!({
                "text": clipboard::text().unwrap_or_default(),
                "html": clipboard::html().unwrap_or_default(),
            });
            if let Err(why) = view.evaluate_script(&format!("__dnacalcClipboard({number}, {held})")) {
                eprintln!("dna-calc: the clipboard did not reach the page: {why}");
            }
        }
        return true;
    }
    let Some(size) = message.strip_prefix("mac:paper ") else { return false };
    PAPER.set(paper(size));
    true
}

thread_local! {
    /// The paper of the page that prints next. The page names it right before it asks to print.
    static PAPER: Cell<Option<NSSize>> = const { Cell::new(None) };
}

/// The paper in points for a page's `width height` in CSS pixels.
fn paper(size: &str) -> Option<NSSize> {
    let (width, height) = size.split_once(' ')?;
    let points = |pixels: &str| pixels.parse::<f64>().ok().map(|pixels| pixels * 0.75).filter(|points| (1.0..=100_000.0).contains(points));
    Some(NSSize::new(points(width)?, points(height)?))
}

/// WebKit ignores `window.print()` unless the view's delegate answers for it, and wry's has no such method. The page waits
/// until the print window closes, as in a browser.
fn offer_printing(view: &wry::WebView) {
    let view = view.webview();
    // SAFETY: the types are those of WebKit's `_webView:printFrame:pdfFirstPageSize:completionHandler:`: the view, the
    // frame, a size and a block without arguments. WebKit reads what a delegate answers when it is set, so it is set again.
    unsafe {
        let delegate: Option<Retained<AnyObject>> = msg_send![&*view, UIDelegate];
        let Some(delegate) = delegate else { return };
        let call = std::mem::transmute::<
            unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, NonNull<NSView>, *mut AnyObject, NSSize, NonNull<Block<dyn Fn()>>),
            Imp,
        >(print_frame);
        let class: *const objc2::runtime::AnyClass = delegate.class();
        // False once an earlier window has added it.
        let _ = ffi::class_addMethod(
            class.cast_mut(),
            sel!(_webView:printFrame:pdfFirstPageSize:completionHandler:),
            call,
            c"v@:@@{CGSize=dd}@?".as_ptr(),
        );
        let _: () = msg_send![&*view, setUIDelegate: None::<&AnyObject>];
        let _: () = msg_send![&*view, setUIDelegate: &*delegate];
    }
}

unsafe extern "C-unwind" fn print_frame(
    _: NonNull<AnyObject>, _: Sel, view: NonNull<NSView>, frame: *mut AnyObject, _: NSSize, done: NonNull<Block<dyn Fn()>>,
) {
    // SAFETY: WebKit's own arguments, which live as long as this call; the block is copied to live longer.
    let (view, done) = unsafe { (view.as_ref(), done.as_ref().copy()) };
    let info = NSPrintInfo::sharedPrintInfo();
    // The system's settings stay as they are.
    // SAFETY: a copy of a print info is one.
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*info, copy] };
    if let Some(size) = PAPER.take() {
        info.setPaperSize(size);
        // The page has its margins in it.
        info.setTopMargin(0.0);
        info.setBottomMargin(0.0);
        info.setLeftMargin(0.0);
        info.setRightMargin(0.0);
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
    }
    // SAFETY: WebKit's method for one frame of a page, with the frame it named; without it the whole page prints.
    let job: Option<Retained<NSPrintOperation>> = unsafe {
        if view.respondsToSelector(sel!(_printOperationWithPrintInfo:forFrame:)) {
            msg_send![view, _printOperationWithPrintInfo: &*info, forFrame: frame]
        } else {
            msg_send![view, printOperationWithPrintInfo: &*info]
        }
    };
    let (Some(job), Some(window)) = (job, view.window()) else {
        done.call(());
        return;
    };
    // WebKit's printing view starts without a size, and AppKit then finds no pages in it.
    if let Some(pages) = job.view() {
        pages.setFrame(view.bounds());
    }
    run(&job, &window, done);
}

/// Shows the print window on `window` and calls `done` once it has closed.
fn run(job: &NSPrintOperation, window: &NSWindow, done: RcBlock<dyn Fn()>) {
    let closed = Closed::alloc(main_thread()).set_ivars(done);
    // SAFETY: NSObject's own initializer.
    let closed: Retained<Closed> = unsafe { msg_send![super(closed), init] };
    // AppKit keeps no hold of it. `closed` lets go.
    let closed = Retained::into_raw(closed);
    // SAFETY: the method has the arguments that AppKit gives it, and the object lives until then.
    unsafe {
        job.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            Some(&*closed.cast::<AnyObject>()),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            std::ptr::null_mut(),
        );
    }
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and it has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DnaCalcPrintClosed"]
    #[ivars = RcBlock<dyn Fn()>]
    struct Closed;

    unsafe impl NSObjectProtocol for Closed {}

    impl Closed {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn closed(&self, _: &NSPrintOperation, _: bool, _: *mut c_void) {
            self.ivars().call(());
            // SAFETY: `run` gave up its hold for this one call. AppKit is still in the object's method, so it goes later.
            if let Some(own) = unsafe { Retained::from_raw(std::ptr::from_ref(self).cast_mut()) } {
                let _ = Retained::autorelease_ptr(own);
            }
        }
    }
);

#[cfg(test)]
mod tests {
    #[test]
    fn the_paper_is_the_page_in_points() {
        let size = |text| super::paper(text).map(|size| (size.width, size.height));
        assert_eq!(size("1056 816"), Some((792.0, 612.0)));
        assert_eq!(size(""), None);
        assert_eq!(size("0 816"), None);
        assert_eq!(size("NaN 816"), None);
    }
}
