//! Entry points for the platform hosts.

pub mod c;
#[cfg(any(target_os = "android", feature = "jni"))]
pub mod java;

/// On platforms without Java there is nothing to export.
#[cfg(not(any(target_os = "android", feature = "jni")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __export_jni {
    ($modules:expr) => {};
}

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use crate::{Engine, Handle, Host, Inbox, Modules, channel};

/// An app as the platform sees it. Usable from any thread.
pub struct App {
    pub(crate) handle: Handle,
    host: Arc<dyn Host>,
    /// Taken by the first call to [`App::run`].
    start: Mutex<Option<(Modules, Inbox)>>,
}

impl App {
    pub(crate) fn new(host: Arc<dyn Host>, modules: Modules) -> App {
        let (handle, inbox) = channel();
        App { handle, host, start: Mutex::new(Some((modules, inbox))) }
    }

    /// Runs the app on this thread until shutdown.
    pub(crate) fn run(&self) {
        let start = self.start.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some((modules, inbox)) = start else {
            self.host.error("the app is already running", "");
            return;
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            let host = Arc::clone(&self.host);
            match Engine::new(host, modules, self.handle.clone(), inbox) {
                Ok(engine) => engine.run(),
                Err(error) => self.host.error(&error.message, &error.stack),
            }
        }));
        if result.is_err() {
            self.host.error("the native core panicked. This is a bug in Ferrous Native", "");
        }
    }
}
