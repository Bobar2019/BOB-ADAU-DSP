//! Browser file access: `<input type="file">` uploads and Blob downloads.
//!
//! The browser has no filesystem paths. A picked file's bytes land in a thread-local queue that
//! `App::logic` drains — the same hand-off the macOS Finder open handler uses — and saving or
//! exporting downloads a Blob under the chosen name.

use eframe::egui;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Blob, BlobPropertyBag, FileReader, HtmlAnchorElement, HtmlInputElement, Url};

/// A file the user chose in the browser's file picker.
pub(crate) struct Picked {
    pub(crate) name: String,
    pub(crate) bytes: Vec<u8>,
}

thread_local! {
    /// Files whose bytes finished loading, waiting for the next `logic` pass.
    static PICKED: std::cell::RefCell<Vec<Picked>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The egui Context, woken when a picker or a reader finishes.
    static CONTEXT: std::cell::RefCell<Option<egui::Context>> = const { std::cell::RefCell::new(None) };
}

/// Remember the egui context so a finished read can ask for a repaint.
pub(crate) fn set_context(ctx: egui::Context) {
    CONTEXT.with(|c| *c.borrow_mut() = Some(ctx));
}

/// The oldest file picked since the last call (normally zero or one per frame).
pub(crate) fn take_picked() -> Option<Picked> {
    PICKED.with(|q| {
        let mut q = q.borrow_mut();
        if q.is_empty() {
            None
        } else {
            Some(q.remove(0))
        }
    })
}

fn wake() {
    CONTEXT.with(|c| {
        if let Some(ctx) = c.borrow().as_ref() {
            ctx.request_repaint();
        }
    });
}

/// Show the browser's file picker, accepting the comma-separated extensions in `accept` (e.g.
/// `".adauproj,.dspproj"`). The chosen file is queued for [`take_picked`].
pub(crate) fn pick_file(accept: &str) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    let Some(body) = document.body() else { return };
    let Ok(el) = document.create_element("input") else { return };
    let Ok(input) = el.dyn_into::<HtmlInputElement>() else { return };
    input.set_type("file");
    input.set_accept(accept);
    input.set_multiple(false);
    let _ = input.set_attribute("style", "display:none");
    let _ = body.append_child(&input);

    let picked_input = input.clone();
    let on_change = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        if let Some(files) = picked_input.files() {
            for i in 0..files.length() {
                let Some(file) = files.get(i) else { continue };
                let name = file.name();
                let Ok(reader) = FileReader::new() else { continue };
                let r = reader.clone();
                let on_load = Closure::<dyn FnMut()>::new(move || {
                    let bytes = r
                        .result()
                        .ok()
                        .and_then(|v| v.dyn_into::<js_sys::ArrayBuffer>().ok())
                        .map(|buf| js_sys::Uint8Array::new(&buf).to_vec())
                        .unwrap_or_default();
                    PICKED.with(|q| q.borrow_mut().push(Picked { name: name.clone(), bytes }));
                    wake();
                });
                reader.set_onloadend(Some(on_load.as_ref().unchecked_ref()));
                if reader.read_as_array_buffer(&file).is_err() {
                    wake();
                }
                on_load.forget();
            }
        }
        picked_input.remove();
    });
    let _ = input.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
    on_change.forget();
    input.click();
}

/// Offer `bytes` as a file download named `name` with MIME type `mime`.
pub(crate) fn download(name: &str, mime: &str, bytes: &[u8]) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    let Some(body) = document.body() else { return };
    let array = js_sys::Uint8Array::new_from_slice(bytes);
    let blob_parts = js_sys::Array::new();
    blob_parts.push(&array);
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&blob_parts, &options) else { return };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else { return };
    let Ok(el) = document.create_element("a") else { return };
    let Ok(a) = el.dyn_into::<HtmlAnchorElement>() else { return };
    a.set_href(&url);
    a.set_download(name);
    let _ = a.set_attribute("style", "display:none");
    let _ = body.append_child(&a);
    a.click();
    a.remove();
    let _ = Url::revoke_object_url(&url);
}
