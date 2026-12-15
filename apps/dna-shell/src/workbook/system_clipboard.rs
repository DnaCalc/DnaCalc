use dna_kit::Session;

/// After a key the session left to the browser: when it was a Ctrl+V and no paste event follows,
/// Paste runs inside the workbook, so the key is never lost.
pub(super) fn after_key(session: Session) {
    #[cfg(target_arch = "wasm32")]
    if dna_kit::system_clipboard::paste_deferred(session) {
        leptos::prelude::set_timeout(
            move || {
                dna_kit::system_clipboard::paste_event_missed(session);
            },
            std::time::Duration::from_millis(300),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = session;
}
