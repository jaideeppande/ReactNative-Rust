//! The JNI interface, used by the Kotlin host. The other side is
//! `NativeBridge.kt`, whose contract every function here relies on: `app` is
//! a pointer from `create` that has not been passed to `destroy`.
#![allow(missing_docs, reason = "see NativeBridge.kt")]

use std::sync::Arc;

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JString, JValue};
// Public for `__export_jni!`.
pub use jni::EnvUnowned;
pub use jni::objects::{JClass, JObject};
use jni::refs::Global;
use jni::sys::{jfloat, jint, jlong};
use jni::{Env, JavaVM, jni_sig, jni_str};

use super::App;
use super::c::touch_phase;
use crate::{Host, LogLevel, Modules, SurfaceSize, Touch, Value};

/// Defines the JNI entry point that knows the app's modules.
#[doc(hidden)]
#[macro_export]
macro_rules! __export_jni {
    ($modules:expr) => {
        /// See `NativeBridge.kt`.
        #[unsafe(no_mangle)]
        #[allow(non_snake_case)]
        pub extern "system" fn Java_dev_ferrousnative_NativeBridge_create<'local>(
            env: $crate::ffi::java::EnvUnowned<'local>,
            _class: $crate::ffi::java::JClass<'local>,
            host: $crate::ffi::java::JObject<'local>,
        ) -> i64 {
            $crate::ffi::java::create(env, host, $modules)
        }
    };
}

/// Calls a `dev.ferrousnative.NativeHost`.
struct JavaHost {
    vm: JavaVM,
    object: Global<JObject<'static>>,
}

impl JavaHost {
    /// Runs `body` with a JNI environment. The JavaScript thread is a Java
    /// thread already, so attaching it costs next to nothing.
    fn with_env<T>(
        &self,
        body: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
    ) -> Option<T> {
        self.vm
            .attach_current_thread(|env| {
                let result = body(env, &self.object);
                if env.exception_check() {
                    // A host bug. Print it, and keep the app alive.
                    env.exception_describe();
                    env.exception_clear();
                }
                result
            })
            .ok()
    }
}

impl Host for JavaHost {
    fn mount(&self, surface: u32, batch: &[u8]) {
        self.with_env(|env, host| {
            let batch = env.byte_array_from_slice(batch)?;
            let args = [JValue::Int(surface as jint), JValue::Object(&batch)];
            env.call_method(host, jni_str!("onMount"), jni_sig!("(I[B)V"), &args)?;
            Ok(())
        });
    }

    fn measure_text(&self, content: &[u8], max_width: Option<f32>) -> (f32, f32) {
        self.with_env(|env, host| {
            let content = env.byte_array_from_slice(content)?;
            let args = [JValue::Object(&content), JValue::Float(max_width.unwrap_or(-1.0))];
            let packed =
                env.call_method(host, jni_str!("measureText"), jni_sig!("([BF)J"), &args)?.j()?;
            // Two floats in one long, to avoid allocating an array.
            Ok((f32::from_bits((packed >> 32) as u32), f32::from_bits(packed as u32)))
        })
        .unwrap_or_default()
    }

    fn log(&self, level: LogLevel, message: &str) {
        self.with_env(|env, host| {
            let message = JString::from_str(env, message)?;
            let args = [JValue::Int(level as jint), JValue::Object(&message)];
            env.call_method(host, jni_str!("log"), jni_sig!("(ILjava/lang/String;)V"), &args)?;
            Ok(())
        });
    }

    fn error(&self, message: &str, stack: &str) {
        self.with_env(|env, host| {
            let message = JString::from_str(env, message)?;
            let stack = JString::from_str(env, stack)?;
            let args = [JValue::Object(&message), JValue::Object(&stack)];
            env.call_method(
                host,
                jni_str!("onError"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                &args,
            )?;
            Ok(())
        });
    }
}

/// Runs the body of a native method. Errors and panics become Java exceptions.
fn native<'local, T: Default + 'local>(
    mut env: EnvUnowned<'local>,
    body: impl FnOnce(&mut Env<'local>) -> jni::errors::Result<T>,
) -> T {
    env.with_env(body).resolve::<ThrowRuntimeExAndDefault>()
}

pub fn create<'local>(
    env: EnvUnowned<'local>,
    host: JObject<'local>,
    modules: fn() -> Modules,
) -> jlong {
    native(env, |env| {
        let host = JavaHost { vm: env.get_java_vm()?, object: env.new_global_ref(host)? };
        Ok(Arc::into_raw(Arc::new(App::new(Arc::new(host), modules()))) as jlong)
    })
}

/// # Safety
///
/// `app` must follow the contract at the top of this file.
unsafe fn app<'a>(app: jlong) -> &'a App {
    // SAFETY: per this function's contract.
    unsafe { &*(app as *const App) }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_run<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
) {
    native(env, |_| {
        // SAFETY: per NativeBridge.kt. `destroy` comes after this returns.
        unsafe { app(pointer) }.run();
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_shutdown<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
) {
    // SAFETY: per NativeBridge.kt.
    unsafe { app(pointer) }.handle.shutdown();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_destroy<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
) {
    native(env, |_| {
        // SAFETY: per NativeBridge.kt, this is the last use of the pointer,
        // which came from `Arc::into_raw`.
        drop(unsafe { Arc::from_raw(pointer as *const App) });
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_load<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    code: JByteArray<'local>,
    url: JString<'local>,
) {
    native(env, |env| {
        let code = env.convert_byte_array(&code)?;
        let url = url.try_to_string(env)?;
        // SAFETY: per NativeBridge.kt.
        unsafe { app(pointer) }.handle.load(code, url);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_startSurface<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    surface: jint,
    name: JString<'local>,
    props: JByteArray<'local>,
    width: jfloat,
    height: jfloat,
    scale: jfloat,
) {
    native(env, |env| {
        let name = name.try_to_string(env)?;
        let props = Value::decode(&env.convert_byte_array(&props)?).unwrap_or_default();
        let size = SurfaceSize { width, height, scale };
        // SAFETY: per NativeBridge.kt.
        unsafe { app(pointer) }.handle.start_surface(surface as u32, name, props, size);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_resizeSurface<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    surface: jint,
    width: jfloat,
    height: jfloat,
    scale: jfloat,
) {
    let size = SurfaceSize { width, height, scale };
    // SAFETY: per NativeBridge.kt.
    unsafe { app(pointer) }.handle.resize_surface(surface as u32, size);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_stopSurface<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    surface: jint,
) {
    // SAFETY: per NativeBridge.kt.
    unsafe { app(pointer) }.handle.stop_surface(surface as u32);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_touch<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    surface: jint,
    id: jint,
    phase: jint,
    x: jfloat,
    y: jfloat,
) {
    let touch = Touch { id: id as u32, phase: touch_phase(phase), x, y };
    // SAFETY: per NativeBridge.kt.
    unsafe { app(pointer) }.handle.touch(surface as u32, touch);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_ferrousnative_NativeBridge_activate<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer: jlong,
    surface: jint,
    tag: jint,
) {
    // SAFETY: per NativeBridge.kt.
    unsafe { app(pointer) }.handle.activate(surface as u32, tag as u32);
}
