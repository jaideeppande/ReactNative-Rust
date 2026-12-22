//! Mirrors `cpp/shim.h`. See there for what each function does.

use std::ffi::c_void;

#[repr(C)]
pub struct FnhRuntime {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct FnhSink {
    _opaque: [u8; 0],
}

/// `FnhStatus`. Not a Rust enum, because an unexpected value from C would
/// then be undefined behavior.
pub type Status = i32;
pub const OK: Status = 0;
pub const JS_ERROR: Status = 1;

pub type HostCall =
    unsafe extern "C" fn(*mut c_void, u32, *const u8, usize, *mut FnhSink) -> Status;

unsafe extern "C" {
    pub fn fnh_runtime_new(
        context: *mut c_void,
        host_call: HostCall,
        max_heap_bytes: u32,
    ) -> *mut FnhRuntime;
    pub fn fnh_runtime_free(runtime: *mut FnhRuntime);
    pub fn fnh_define(
        runtime: *mut FnhRuntime,
        name: *const u8,
        name_len: usize,
        id: u32,
        out: *mut FnhSink,
    ) -> Status;
    pub fn fnh_evaluate(
        runtime: *mut FnhRuntime,
        code: *const u8,
        len: usize,
        url: *const u8,
        url_len: usize,
        out: *mut FnhSink,
    ) -> Status;
    pub fn fnh_call(
        runtime: *mut FnhRuntime,
        name: *const u8,
        name_len: usize,
        args: *const u8,
        len: usize,
        out: *mut FnhSink,
    ) -> Status;
    pub fn fnh_drain_microtasks(runtime: *mut FnhRuntime, out: *mut FnhSink) -> Status;
    pub fn fnh_sink_new() -> *mut FnhSink;
    pub fn fnh_sink_free(sink: *mut FnhSink);
    pub fn fnh_sink_write(sink: *mut FnhSink, data: *const u8, len: usize);
    pub fn fnh_sink_data(sink: *const FnhSink, len: *mut usize) -> *const u8;
}
