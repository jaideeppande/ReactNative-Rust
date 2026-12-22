//! React Native-style mobile apps in JavaScript, on a Rust core.
//!
//! App developers write React components in JavaScript. This crate runs them,
//! and lets you add native modules written in Rust:
//!
//! ```
//! use ferrous_native::native_module;
//!
//! /// Basic arithmetic.
//! pub struct Calculator;
//!
//! #[native_module]
//! impl Calculator {
//!     /// Adds two numbers.
//!     pub fn add(&self, a: f64, b: f64) -> f64 {
//!         a + b
//!     }
//!
//!     /// Runs on another thread, so JavaScript gets a promise.
//!     #[background]
//!     pub fn slow_sqrt(&self, n: f64) -> Result<f64, String> {
//!         if n < 0.0 { Err("negative".into()) } else { Ok(n.sqrt()) }
//!     }
//! }
//! ```
//!
//! In JavaScript, that is `NativeModules.Calculator.add(1, 2)` and
//! `await NativeModules.Calculator.slowSqrt(2)`. [`module::typescript`]
//! generates the matching types.
//!
//! An app is a Rust library that lists its modules with [`export_app!`]. The
//! Kotlin and Swift hosts load it.

mod engine;
#[doc(hidden)]
pub mod ffi;
mod timers;
mod workers;

// The macros refer to this crate by its public name.
extern crate self as ferrous_native;

pub use engine::{Engine, Handle, Host, Inbox, LogLevel, SurfaceSize, channel};
pub use ferrous_native_core::{Module, ModuleError, Touch, TouchPhase, Value, module};
pub use ferrous_native_macros::{JsObject, native_module};

/// The modules of an app.
pub type Modules = Vec<Box<dyn Module>>;

/// Defines the entry points that the Kotlin and Swift hosts look for.
///
/// Takes a function that returns the app's [`Modules`]. Use it once, in a
/// crate with `crate-type = ["cdylib", "staticlib"]`.
///
/// ```no_run
/// fn modules() -> ferrous_native::Modules {
///     vec![]
/// }
/// ferrous_native::export_app!(modules);
/// # fn main() {}
/// ```
#[macro_export]
macro_rules! export_app {
    ($modules:expr) => {
        /// # Safety
        ///
        /// See `ferrous_native.h`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn ferrous_native_create(
            host: $crate::ffi::c::FerrousHost,
        ) -> *const $crate::ffi::App {
            // SAFETY: the caller upholds the contract in `ferrous_native.h`.
            unsafe { $crate::ffi::c::create(host, $modules) }
        }

        $crate::__export_jni!($modules);
    };
}
