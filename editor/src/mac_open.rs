//! Files opened from the OS while the editor is running (macOS Finder double-click on a
//! `.adauproj` or `.dspproj`).
//!
//! eframe/winit 0.30 does not forward the macOS `application:openURLs:` delegate callback, so on
//! macOS we register our own handler for the Apple `open documents` event (`aevt`/`odoc`) before
//! the event loop starts, queue the paths it receives, and the editor drains that queue each frame
//! (see [`App::logic`](crate::App::logic)). Elsewhere this is a no-op.

/// Register the macOS `open documents` handler. Call once, early in `main`, before the event loop.
/// No-op outside macOS.
#[cfg(not(target_os = "macos"))]
pub(crate) fn install() {}

/// Remember the egui context for the repaint wake-up of an OS open request. No-op outside macOS.
#[cfg(not(target_os = "macos"))]
pub(crate) fn set_context(_ctx: egui::Context) {}

/// Paths the OS asked us to open since the last call (always empty outside macOS).
#[cfg(not(target_os = "macos"))]
pub(crate) fn take_opened() -> Vec<std::path::PathBuf> {
    Vec::new()
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, Sel};
    use objc2::{class, declare_class, msg_send, msg_send_id, mutability, ClassType, DeclaredClass};
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    /// FourCC `'----'`: the direct object of an Apple event.
    const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    /// FourCC `'aevt'`: core Apple event class.
    const EVENT_CLASS_CORE: u32 = u32::from_be_bytes(*b"aevt");
    /// FourCC `'odoc'`: open documents.
    const EVENT_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");

    /// Paths received from the OS and not yet opened by the editor.
    fn queue() -> &'static Mutex<Vec<PathBuf>> {
        static QUEUE: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    /// Paths the OS asked us to open since the last call.
    pub(crate) fn take_opened() -> Vec<PathBuf> {
        std::mem::take(&mut *queue().lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Set once an egui context exists, so an open request can wake the event loop (Finder may hand
    /// us a file while the app is idle and no frame is being drawn).
    pub(crate) fn set_context(ctx: egui::Context) {
        let _ = CTX.set(ctx);
    }

    fn wake() {
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }

    static CTX: OnceLock<egui::Context> = OnceLock::new();

    declare_class!(
        struct OpenDocsHandler;

        // SAFETY:
        // - NSObject has no subclassing requirements.
        // - Interior mutability is our only need (the state lives in a global queue, not ivars).
        // - No `Drop` implementation.
        unsafe impl ClassType for OpenDocsHandler {
            type Super = NSObject;
            type Mutability = mutability::InteriorMutable;
            const NAME: &'static str = "BobAdauOpenDocsHandler";
        }

        impl DeclaredClass for OpenDocsHandler {}

        // SAFETY: selector matches the Apple event handler protocol method signature
        // (`handleOpenDocumentsEvent:replyEvent:`), called by NSAppleEventManager on the main thread.
        unsafe impl OpenDocsHandler {
            #[method(handleOpenDocumentsEvent:replyEvent:)]
            fn handle_open_documents(&self, event: &AnyObject, _reply: &AnyObject) {
                let mut paths = Vec::new();
                unsafe {
                    let direct: Option<Retained<AnyObject>> =
                        msg_send_id![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT];
                    if let Some(direct) = direct {
                        let n: isize = msg_send![&direct, numberOfItems];
                        if n > 0 {
                            for i in 0..n {
                                let item: Retained<AnyObject> =
                                    msg_send_id![&direct, descriptorAtIndex: i];
                                if let Some(p) = descriptor_path(&item) {
                                    paths.push(p);
                                }
                            }
                        } else if let Some(p) = descriptor_path(&direct) {
                            paths.push(p);
                        }
                    }
                }
                if !paths.is_empty() {
                    queue().lock().unwrap_or_else(|e| e.into_inner()).extend(paths);
                    wake();
                }
            }
        }
    );

    /// Path of a descriptor holding a file URL (`file:///…`) or a plain path string.
    unsafe fn descriptor_path(desc: &AnyObject) -> Option<PathBuf> {
        let url: Option<Retained<AnyObject>> = msg_send_id![desc, fileURLValue];
        let text = match url {
            Some(url) => {
                let path: Option<Retained<AnyObject>> = msg_send_id![&url, path];
                path?
            }
            None => {
                let s: Option<Retained<AnyObject>> = msg_send_id![desc, stringValue];
                s?
            }
        };
        let utf8: *const std::ffi::c_char = msg_send![&text, UTF8String];
        if utf8.is_null() {
            return None;
        }
        Some(PathBuf::from(OsStr::from_bytes(CStr::from_ptr(utf8).to_bytes())))
    }

    /// Register the macOS `open documents` handler. Call once, early in `main`, before the event loop.
    pub(crate) fn install() {
        // NSAppleEventManager does not retain the handler: leak it for the process lifetime so it
        // stays alive as long as the application runs (called once, at start-up).
        unsafe {
            let handler: Retained<OpenDocsHandler> = msg_send_id![OpenDocsHandler::alloc(), init];
            let manager: Retained<AnyObject> =
                msg_send_id![class!(NSAppleEventManager), sharedAppleEventManager];
            let _: () = msg_send![
                &manager,
                setEventHandler: &*handler,
                andSelector: Sel::register("handleOpenDocumentsEvent:replyEvent:"),
                forEventClass: EVENT_CLASS_CORE,
                andEventID: EVENT_OPEN_DOCUMENTS
            ];
            std::mem::forget(handler);
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) use mac::{install, set_context, take_opened};
