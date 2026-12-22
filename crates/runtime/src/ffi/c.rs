//! The C interface, used by the Swift host. Documented in
//! `include/ferrous_native.h`, whose contract every function here relies on.
#![allow(clippy::missing_safety_doc, reason = "see the header")]
#![allow(missing_docs, reason = "see the header")]

use std::ffi::c_void;
use std::sync::Arc;

use super::App;
use crate::{Host, LogLevel, Modules, SurfaceSize, Touch, TouchPhase, Value};

#[repr(C)]
pub struct FerrousHost {
    pub context: *mut c_void,
    pub mount: unsafe extern "C" fn(*mut c_void, u32, *const u8, usize),
    pub measure_text: unsafe extern "C" fn(*mut c_void, *const u8, usize, f32, *mut f32, *mut f32),
    pub log: unsafe extern "C" fn(*mut c_void, i32, *const u8, usize),
    pub error: unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize),
    pub release: unsafe extern "C" fn(*mut c_void),
}

// SAFETY: the header requires the functions to accept calls from the thread
// that runs the app, whichever that is, and `release` from any thread. Calls
// never overlap, because only that one thread makes them.
unsafe impl Send for FerrousHost {}
// SAFETY: as above.
unsafe impl Sync for FerrousHost {}

impl Drop for FerrousHost {
    fn drop(&mut self) {
        // SAFETY: dropping happens once, after the last use of `context`.
        unsafe { (self.release)(self.context) }
    }
}

impl Host for FerrousHost {
    fn mount(&self, surface: u32, batch: &[u8]) {
        // SAFETY: `batch` is valid for the call.
        unsafe { (self.mount)(self.context, surface, batch.as_ptr(), batch.len()) }
    }

    fn measure_text(&self, content: &[u8], max_width: Option<f32>) -> (f32, f32) {
        let (mut width, mut height) = (0.0, 0.0);
        // SAFETY: all pointers are valid for the call.
        unsafe {
            (self.measure_text)(
                self.context,
                content.as_ptr(),
                content.len(),
                max_width.unwrap_or(-1.0),
                &mut width,
                &mut height,
            );
        }
        (width, height)
    }

    fn log(&self, level: LogLevel, message: &str) {
        // SAFETY: `message` is valid for the call.
        unsafe { (self.log)(self.context, level as i32, message.as_ptr(), message.len()) }
    }

    fn error(&self, message: &str, stack: &str) {
        // SAFETY: both strings are valid for the call.
        unsafe {
            (self.error)(
                self.context,
                message.as_ptr(),
                message.len(),
                stack.as_ptr(),
                stack.len(),
            );
        }
    }
}

/// The body of `ferrous_native_create`.
pub unsafe fn create(host: FerrousHost, modules: fn() -> Modules) -> *const App {
    Arc::into_raw(Arc::new(App::new(Arc::new(host), modules())))
}

/// Reads bytes from the host.
///
/// # Safety
///
/// `data` must point to `len` readable bytes, or `len` must be 0.
unsafe fn bytes<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        // SAFETY: per this function's contract.
        unsafe { std::slice::from_raw_parts(data, len) }
    }
}

/// # Safety
///
/// As for [`bytes`].
unsafe fn text(data: *const u8, len: usize) -> String {
    // SAFETY: per this function's contract.
    String::from_utf8_lossy(unsafe { bytes(data, len) }).into_owned()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_run(app: *const App) {
    // Holds a reference of its own while the app runs.
    // SAFETY: the header requires `app` to be live.
    let app = unsafe {
        Arc::increment_strong_count(app);
        Arc::from_raw(app)
    };
    app.run();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_shutdown(app: *const App) {
    // SAFETY: the header requires `app` to be live.
    unsafe { &*app }.handle.shutdown();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_destroy(app: *const App) {
    // SAFETY: the header requires this to be the last use of `app`, which came
    // from `Arc::into_raw`.
    drop(unsafe { Arc::from_raw(app) });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_load(
    app: *const App,
    code: *const u8,
    len: usize,
    url: *const u8,
    url_len: usize,
) {
    // SAFETY: the header requires `app` to be live and the ranges valid.
    let (app, code, url) = unsafe { (&*app, bytes(code, len), text(url, url_len)) };
    app.handle.load(code.to_vec(), url);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_start_surface(
    app: *const App,
    surface: u32,
    name: *const u8,
    name_len: usize,
    props: *const u8,
    props_len: usize,
    width: f32,
    height: f32,
    scale: f32,
) {
    // SAFETY: the header requires `app` to be live and the ranges valid.
    let (app, name, props) = unsafe { (&*app, text(name, name_len), bytes(props, props_len)) };
    let props = Value::decode(props).unwrap_or_default();
    app.handle.start_surface(surface, name, props, SurfaceSize { width, height, scale });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_resize_surface(
    app: *const App,
    surface: u32,
    width: f32,
    height: f32,
    scale: f32,
) {
    // SAFETY: the header requires `app` to be live.
    unsafe { &*app }.handle.resize_surface(surface, SurfaceSize { width, height, scale });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_stop_surface(app: *const App, surface: u32) {
    // SAFETY: the header requires `app` to be live.
    unsafe { &*app }.handle.stop_surface(surface);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_touch(
    app: *const App,
    surface: u32,
    touch: u32,
    phase: i32,
    x: f32,
    y: f32,
) {
    // SAFETY: the header requires `app` to be live.
    unsafe { &*app }.handle.touch(surface, Touch { id: touch, phase: touch_phase(phase), x, y });
}

/// Unknown phases cancel, which can never press anything by accident.
pub(super) fn touch_phase(phase: i32) -> TouchPhase {
    match phase {
        0 => TouchPhase::Begin,
        1 => TouchPhase::Move,
        2 => TouchPhase::End,
        _ => TouchPhase::Cancel,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferrous_native_activate(app: *const App, surface: u32, tag: u32) {
    // SAFETY: the header requires `app` to be live.
    unsafe { &*app }.handle.activate(surface, tag);
}
