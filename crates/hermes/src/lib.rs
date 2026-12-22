//! Safe, minimal bindings to the [Hermes] JavaScript engine.
//!
//! JavaScript and Rust exchange plain data only, as [`Value`]s. Rust never
//! holds a JavaScript object, so the garbage collector and the borrow checker
//! never have to agree on anything.
//!
//! [Hermes]: https://github.com/facebook/hermes

mod ffi;

use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

use ferrous_native_core::Value;
use thiserror::Error;

/// Something JavaScript threw and did not catch.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{message}")]
pub struct JsError {
    /// The error's message.
    pub message: String,
    /// The JavaScript stack trace, if there is one.
    pub stack: String,
}

/// A function that JavaScript can call. An `Err` is thrown as an `Error`.
pub type HostFunction = Box<dyn Fn(&[Value]) -> Result<Value, String>>;

/// A JavaScript engine.
///
/// It belongs to the thread that created it, which the compiler enforces by
/// this type being neither `Send` nor `Sync`.
pub struct Runtime {
    raw: NonNull<ffi::FnhRuntime>,
    sink: NonNull<ffi::FnhSink>,
    /// From `Box::into_raw`. A raw pointer because C++ also holds it.
    functions: NonNull<Vec<HostFunction>>,
    _single_threaded: PhantomData<*mut ()>,
}

impl Runtime {
    /// Starts an engine whose heap may grow to `max_heap_bytes`.
    pub fn new(max_heap_bytes: u32) -> Result<Runtime, JsError> {
        let functions = NonNull::from(Box::leak(Box::new(Vec::new())));
        // SAFETY: `functions` stays valid until after the runtime is freed in
        // `Drop`, and `host_call` upholds the contract in shim.h.
        let raw =
            unsafe { ffi::fnh_runtime_new(functions.as_ptr().cast(), host_call, max_heap_bytes) };
        // SAFETY: no preconditions. It returns a valid sink or terminates.
        let sink = unsafe { ffi::fnh_sink_new() };
        match (NonNull::new(raw), NonNull::new(sink)) {
            (Some(raw), Some(sink)) => {
                Ok(Runtime { raw, sink, functions, _single_threaded: PhantomData })
            }
            (raw, _) => {
                // SAFETY: these came from the matching constructors, are not
                // used again, and freeing a null sink does nothing.
                unsafe {
                    if let Some(raw) = raw {
                        ffi::fnh_runtime_free(raw.as_ptr());
                    }
                    ffi::fnh_sink_free(sink);
                    drop(Box::from_raw(functions.as_ptr()));
                }
                Err(JsError { message: "could not start Hermes".into(), stack: String::new() })
            }
        }
    }

    /// Defines a global function.
    ///
    /// The function cannot reach this `Runtime`, so it cannot re-enter
    /// JavaScript.
    pub fn define(
        &mut self,
        name: &str,
        function: impl Fn(&[Value]) -> Result<Value, String> + 'static,
    ) -> Result<(), JsError> {
        // SAFETY: `&mut self` means no JavaScript, and so no host function, is
        // running. Nothing else refers to the vector.
        let functions = unsafe { self.functions.as_mut() };
        let id = u32::try_from(functions.len()).expect("fewer than 4 billion host functions");
        functions.push(Box::new(function));
        // SAFETY: the pointers are valid for the call and `raw` is live.
        let status = unsafe {
            ffi::fnh_define(self.raw.as_ptr(), name.as_ptr(), name.len(), id, self.sink.as_ptr())
        };
        self.finish(status).map(drop)
    }

    /// Runs JavaScript source, or bytecode made by the matching `hermesc`.
    ///
    /// Release builds of Hermes for phones accept only bytecode. Bytecode is
    /// trusted: Hermes does not verify it, so load only what you built.
    pub fn evaluate(&mut self, code: &[u8], url: &str) -> Result<(), JsError> {
        // SAFETY: the pointers are valid for the call and `raw` is live.
        let status = unsafe {
            ffi::fnh_evaluate(
                self.raw.as_ptr(),
                code.as_ptr(),
                code.len(),
                url.as_ptr(),
                url.len(),
                self.sink.as_ptr(),
            )
        };
        self.finish(status).map(drop)
    }

    /// Calls a global function.
    pub fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, JsError> {
        let args = Value::Array(args).encode();
        // SAFETY: the pointers are valid for the call and `raw` is live.
        let status = unsafe {
            ffi::fnh_call(
                self.raw.as_ptr(),
                name.as_ptr(),
                name.len(),
                args.as_ptr(),
                args.len(),
                self.sink.as_ptr(),
            )
        };
        self.finish(status)
    }

    /// Runs pending promise callbacks until there are none left.
    pub fn drain_microtasks(&mut self) -> Result<(), JsError> {
        // SAFETY: both pointers are live.
        let status = unsafe { ffi::fnh_drain_microtasks(self.raw.as_ptr(), self.sink.as_ptr()) };
        self.finish(status).map(drop)
    }

    /// Reads the sink after a call into C++.
    fn finish(&mut self, status: ffi::Status) -> Result<Value, JsError> {
        let mut len = 0;
        // SAFETY: the sink is live, and nothing writes to it while we read.
        let bytes = unsafe {
            let data = ffi::fnh_sink_data(self.sink.as_ptr(), &mut len);
            // An empty std::vector may have a null pointer, which a slice
            // must not.
            if len == 0 { &[][..] } else { std::slice::from_raw_parts(data, len) }
        };
        let value = if bytes.is_empty() { Ok(Value::Undefined) } else { Value::decode(bytes) };
        match (status, value) {
            (ffi::OK, Ok(value)) => Ok(value),
            (_, Ok(error)) => {
                let field =
                    |name| error.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
                Err(JsError { message: field("message"), stack: field("stack") })
            }
            (_, Err(error)) => Err(JsError {
                message: format!("Hermes returned an unreadable value: {error}"),
                stack: String::new(),
            }),
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: all three came from the matching constructors and are not
        // used again. The runtime goes first because it uses `functions`.
        unsafe {
            ffi::fnh_runtime_free(self.raw.as_ptr());
            ffi::fnh_sink_free(self.sink.as_ptr());
            drop(Box::from_raw(self.functions.as_ptr()));
        }
    }
}

/// Entry point for every host function.
///
/// # Safety
///
/// `context` must be the vector passed to `fnh_runtime_new`, `args` must point
/// to `len` bytes, and `out` must be a live sink.
unsafe extern "C" fn host_call(
    context: *mut c_void,
    id: u32,
    args: *const u8,
    len: usize,
    out: *mut ffi::FnhSink,
) -> ffi::Status {
    // A panic must not unwind into C++, so it becomes a JavaScript error.
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: per this function's contract. Only `define` changes the
        // vector, and it cannot run while JavaScript does.
        let functions = unsafe { &*context.cast::<Vec<HostFunction>>() };
        // SAFETY: per this function's contract. `args` is never empty, since
        // it always holds at least an array tag, so it is not null.
        let bytes = unsafe { std::slice::from_raw_parts(args, len) };
        let function = functions.get(id as usize).ok_or("unknown host function")?;
        let args = Value::decode(bytes).map_err(|error| error.to_string())?;
        function(args.as_array().unwrap_or_default())
    }))
    .unwrap_or_else(|panic| {
        let reason = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown reason".into());
        Err(format!("native code panicked: {reason}"))
    });

    let (status, value) = match result {
        Ok(value) => (ffi::OK, value),
        Err(message) => (ffi::JS_ERROR, Value::String(message)),
    };
    let bytes = value.encode();
    // SAFETY: `out` is live and `bytes` is valid for the call.
    unsafe { ffi::fnh_sink_write(out, bytes.as_ptr(), bytes.len()) };
    status
}
