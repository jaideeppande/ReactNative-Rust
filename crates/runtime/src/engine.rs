//! The JavaScript thread: runs the app, and connects it to the core.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use ferrous_native_core::gesture::{self, UiEvent};
use ferrous_native_core::mount::encode_batch;
use ferrous_native_core::{
    Command, Module, ModuleError, PressRecognizer, Tag, TextRequest, Touch, Tree, Value,
};
use ferrous_native_hermes::{JsError, Runtime};

use crate::Modules;
use crate::timers::Timers;
use crate::workers::Workers;

/// How much memory JavaScript may use.
const MAX_HEAP_BYTES: u32 = 512 << 20;

/// The global through which everything enters JavaScript. Defined by the
/// `ferrous-native` npm package.
const RECEIVE: &str = "__ferrous_receive";

/// Severity of a log message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "self-explanatory")]
pub enum LogLevel {
    Debug = 0,
    Info = 1,
    Warning = 2,
    Error = 3,
}

impl LogLevel {
    fn from_value(value: Option<&Value>) -> LogLevel {
        match value.and_then(Value::as_u32) {
            Some(0) => LogLevel::Debug,
            Some(2) => LogLevel::Warning,
            Some(3) => LogLevel::Error,
            _ => LogLevel::Info,
        }
    }
}

/// What the platform must provide.
///
/// Every method is called on the JavaScript thread. Hosts pass batches on to
/// their UI thread, in order.
pub trait Host: Send + Sync + 'static {
    /// Shows changes on a surface. `batch` is an encoded list of
    /// [`MountOp`](ferrous_native_core::MountOp)s.
    fn mount(&self, surface: u32, batch: &[u8]);

    /// Measures text exactly as the platform will draw it. `content` is
    /// encoded like the props of a text widget. Returns width and height.
    fn measure_text(&self, content: &[u8], max_width: Option<f32>) -> (f32, f32);

    /// Shows a message to the developer.
    fn log(&self, level: LogLevel, message: &str);

    /// Reports an error that the app did not handle.
    fn error(&self, message: &str, stack: &str);
}

/// The size of a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceSize {
    /// In density-independent pixels.
    pub width: f32,
    /// In density-independent pixels.
    pub height: f32,
    /// Physical pixels per density-independent pixel.
    pub scale: f32,
}

enum Message {
    Load { code: Vec<u8>, url: String },
    StartSurface { surface: u32, app: String, props: Value, size: SurfaceSize },
    ResizeSurface { surface: u32, size: SurfaceSize },
    StopSurface { surface: u32 },
    Touch { surface: u32, touch: Touch },
    Activate { surface: u32, tag: Tag },
    ModuleResult { call: u32, result: Result<Value, ModuleError> },
    Shutdown,
}

/// Sends work to an [`Engine`] from any thread. Does nothing once the engine
/// has stopped.
#[derive(Clone, Debug)]
pub struct Handle(mpsc::Sender<Message>);

/// The receiving end of a [`Handle`].
#[derive(Debug)]
pub struct Inbox(mpsc::Receiver<Message>);

/// Creates the connection to an [`Engine`]. The handle works immediately, even
/// before the engine exists.
pub fn channel() -> (Handle, Inbox) {
    let (sender, receiver) = mpsc::channel();
    (Handle(sender), Inbox(receiver))
}

impl Handle {
    fn send(&self, message: Message) {
        // Fails only after shutdown, when there is nothing left to do.
        let _ = self.0.send(message);
    }

    /// Runs a script: bytecode from the matching `hermesc`, or source code
    /// where the engine has a compiler.
    pub fn load(&self, code: Vec<u8>, url: impl Into<String>) {
        self.send(Message::Load { code, url: url.into() });
    }

    /// Shows the component that the app registered as `app`.
    pub fn start_surface(
        &self,
        surface: u32,
        app: impl Into<String>,
        props: Value,
        size: SurfaceSize,
    ) {
        self.send(Message::StartSurface { surface, app: app.into(), props, size });
    }

    /// Lays a surface out again at a new size.
    pub fn resize_surface(&self, surface: u32, size: SurfaceSize) {
        self.send(Message::ResizeSurface { surface, size });
    }

    /// Unmounts and forgets a surface.
    pub fn stop_surface(&self, surface: u32) {
        self.send(Message::StopSurface { surface });
    }

    /// Reports a touch.
    pub fn touch(&self, surface: u32, touch: Touch) {
        self.send(Message::Touch { surface, touch });
    }

    /// Presses a widget on behalf of a screen reader or keyboard.
    pub fn activate(&self, surface: u32, tag: Tag) {
        self.send(Message::Activate { surface, tag });
    }

    /// Stops the engine once it has handled everything sent before this.
    pub fn shutdown(&self) {
        self.send(Message::Shutdown);
    }
}

struct Surface {
    tree: Tree,
    press: PressRecognizer,
}

/// A module, the method to call, and its arguments.
type ModuleCall = (Arc<dyn Module>, String, Vec<Value>);

/// Everything that functions called from JavaScript can reach.
struct Shared {
    host: Arc<dyn Host>,
    handle: Handle,
    started: Instant,
    surfaces: RefCell<HashMap<u32, Surface>>,
    timers: RefCell<Timers>,
    modules: HashMap<&'static str, Arc<dyn Module>>,
    workers: RefCell<Workers>,
    /// Background calls that have not been answered yet.
    pending_calls: Cell<usize>,
}

impl Shared {
    fn commit(&self, surface_id: u32, commands: Vec<Command>) -> Result<(), String> {
        let mut surfaces = self.surfaces.borrow_mut();
        // React may still finish some work for a surface that has stopped.
        let Some(surface) = surfaces.get_mut(&surface_id) else { return Ok(()) };
        let mut measure = |request: TextRequest<'_>| {
            self.host.measure_text(&request.content.encode(), request.max_width)
        };
        let commit =
            surface.tree.commit(commands, &mut measure).map_err(|error| error.to_string())?;
        for warning in &commit.warnings {
            self.host.log(LogLevel::Warning, warning);
        }
        if !commit.ops.is_empty() {
            self.host.mount(surface_id, &encode_batch(&commit.ops));
        }
        Ok(())
    }

    fn call_module(&self, args: &[Value]) -> Result<Value, String> {
        let (module, method, args) =
            self.resolve_module(args).map_err(|error| error.to_string())?;
        module.call(&method, &args).map_err(|error| error.to_string())
    }

    /// Like [`Shared::call_module`], on a worker thread. The answer comes back
    /// as a message.
    fn call_module_in_background(&self, args: &[Value]) -> Result<Value, String> {
        let call = args.first().and_then(Value::as_u32).ok_or("invalid call id")?;
        let handle = self.handle.clone();
        self.pending_calls.set(self.pending_calls.get() + 1);
        match self.resolve_module(&args[1..]) {
            Ok((module, method, args)) => self.workers.borrow_mut().run(move || {
                let result = catch_unwind(AssertUnwindSafe(|| module.call(&method, &args)))
                    .unwrap_or_else(|_| Err(ModuleError::Failed(format!("`{method}` panicked"))));
                handle.send(Message::ModuleResult { call, result });
            }),
            Err(error) => handle.send(Message::ModuleResult { call, result: Err(error) }),
        }
        Ok(Value::Undefined)
    }

    fn resolve_module(&self, args: &[Value]) -> Result<ModuleCall, ModuleError> {
        let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        let module = self
            .modules
            .get(text(0))
            .ok_or_else(|| ModuleError::UnknownModule(text(0).to_owned()))?;
        let call_args = args.get(2).and_then(Value::as_array).unwrap_or_default();
        Ok((Arc::clone(module), text(1).to_owned(), call_args.to_vec()))
    }

    fn describe_modules(&self) -> Value {
        Value::Array(
            self.modules
                .values()
                .map(|module| {
                    let spec = module.spec();
                    let methods = spec.methods.iter().map(|method| {
                        Value::object([
                            ("name", method.name.into()),
                            ("background", method.background.into()),
                        ])
                    });
                    Value::object([
                        ("name", spec.name.into()),
                        ("methods", Value::Array(methods.collect())),
                    ])
                })
                .collect(),
        )
    }
}

/// Runs one app. Belongs to the thread that creates it.
pub struct Engine {
    js: Runtime,
    shared: Rc<Shared>,
    inbox: Inbox,
}

impl Engine {
    /// The stack a thread needs to run an engine. Layout and React both
    /// recurse, and this leaves a wide margin.
    pub const STACK_SIZE: usize = 8 << 20;

    /// Starts JavaScript on the current thread.
    pub fn new(
        host: Arc<dyn Host>,
        modules: Modules,
        handle: Handle,
        inbox: Inbox,
    ) -> Result<Engine, JsError> {
        let mut by_name = HashMap::new();
        for module in modules {
            let name = module.spec().name;
            if by_name.insert(name, Arc::from(module)).is_some() {
                let message = format!("two native modules are called `{name}`");
                return Err(JsError { message, stack: String::new() });
            }
        }
        let shared = Rc::new(Shared {
            host,
            handle,
            started: Instant::now(),
            surfaces: RefCell::default(),
            timers: RefCell::default(),
            modules: by_name,
            workers: RefCell::default(),
            pending_calls: Cell::new(0),
        });
        let mut js = Runtime::new(MAX_HEAP_BYTES)?;
        define_functions(&mut js, &shared)?;
        Ok(Engine { js, shared, inbox })
    }

    /// Runs until [`Handle::shutdown`].
    pub fn run(mut self) {
        loop {
            let due = self.shared.timers.borrow_mut().next_due();
            let message = match due {
                None => self.inbox.0.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(due) => {
                    self.inbox.0.recv_timeout(due.saturating_duration_since(Instant::now()))
                }
            };
            match message {
                Ok(Message::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.fire_timer();
        }
    }

    /// Runs until there is nothing left to do, or for `limit` at most.
    /// Returns whether it finished. For tests.
    pub fn run_until_idle(&mut self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            let due = self.shared.timers.borrow_mut().next_due();
            // With nothing to wait for, only take what is already there.
            let wait_until = match due {
                Some(due) => due.min(end),
                None if self.shared.pending_calls.get() > 0 => end,
                None => Instant::now(),
            };
            let wait = wait_until.saturating_duration_since(Instant::now());
            match self.inbox.0.recv_timeout(wait) {
                Ok(Message::Shutdown) | Err(RecvTimeoutError::Disconnected) => return true,
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {
                    if due.is_none() && self.shared.pending_calls.get() == 0 {
                        return true;
                    }
                }
            }
            self.fire_timer();
        }
        false
    }

    /// Fires at most one timer, so that timers and messages take turns.
    fn fire_timer(&mut self) {
        let due = self.shared.timers.borrow_mut().pop_due(Instant::now());
        if let Some(id) = due {
            self.receive("timer", vec![id.into()]);
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Load { code, url } => {
                let result = self.js.evaluate(&code, &url);
                self.settle(result);
            }
            Message::StartSurface { surface, app, props, size } => {
                let tree = Tree::new(size.width, size.height, size.scale);
                let new = Surface { tree, press: PressRecognizer::default() };
                self.shared.surfaces.borrow_mut().insert(surface, new);
                self.receive("start", vec![surface.into(), app.into(), props]);
            }
            Message::ResizeSurface { surface, size } => {
                if let Some(surface) = self.shared.surfaces.borrow_mut().get_mut(&surface) {
                    surface.tree.resize(size.width, size.height, size.scale);
                }
                if let Err(error) = self.shared.commit(surface, Vec::new()) {
                    self.shared.host.error(&error, "");
                }
            }
            Message::StopSurface { surface } => {
                self.receive("stop", vec![surface.into()]);
                self.shared.surfaces.borrow_mut().remove(&surface);
            }
            Message::Touch { surface, touch } => {
                let events = match self.shared.surfaces.borrow_mut().get_mut(&surface) {
                    Some(surface) => surface.press.handle(&surface.tree, touch),
                    None => return,
                };
                self.dispatch(events);
            }
            Message::Activate { surface, tag } => {
                let event = self
                    .shared
                    .surfaces
                    .borrow()
                    .get(&surface)
                    .and_then(|surface| gesture::activate(&surface.tree, tag));
                self.dispatch(event);
            }
            Message::ModuleResult { call, result } => {
                self.shared.pending_calls.set(self.shared.pending_calls.get() - 1);
                let (ok, value) = match result {
                    Ok(value) => (true, value),
                    Err(error) => (false, error.to_string().into()),
                };
                self.receive("moduleResult", vec![call.into(), ok.into(), value]);
            }
            Message::Shutdown => unreachable!("handled by the loops"),
        }
    }

    fn dispatch(&mut self, events: impl IntoIterator<Item = UiEvent>) {
        // One at a time: each event sees the state the previous one left.
        for event in events {
            self.receive("event", vec![event.tag.into(), event.name.into(), event.payload]);
        }
    }

    fn receive(&mut self, kind: &str, mut args: Vec<Value>) {
        args.insert(0, kind.into());
        let result = self.js.call(RECEIVE, args).map(drop);
        self.settle(result);
    }

    /// Finishes one turn of the event loop.
    fn settle(&mut self, result: Result<(), JsError>) {
        for result in [result, self.js.drain_microtasks()] {
            if let Err(error) = result {
                self.shared.host.error(&error.message, &error.stack);
            }
        }
    }
}

fn define_functions(js: &mut Runtime, shared: &Rc<Shared>) -> Result<(), JsError> {
    let mut define = |name: &str, body: fn(&Shared, &[Value]) -> Result<Value, String>| {
        let shared = Rc::clone(shared);
        js.define(name, move |args| body(&shared, args))
    };

    define("__ferrous_commit", |shared, args| {
        let surface = args.first().and_then(Value::as_u32).ok_or("invalid surface")?;
        let commands = args.get(1).and_then(Value::as_array).ok_or("invalid commands")?;
        let commands: Result<Vec<_>, _> = commands.iter().map(Command::from_value).collect();
        shared.commit(surface, commands.map_err(|error| error.to_string())?)?;
        Ok(Value::Undefined)
    })?;
    define("__ferrous_log", |shared, args| {
        let message = args.get(1).and_then(Value::as_str).unwrap_or_default();
        shared.host.log(LogLevel::from_value(args.first()), message);
        Ok(Value::Undefined)
    })?;
    define("__ferrous_reportError", |shared, args| {
        let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        shared.host.error(text(0), text(1));
        Ok(Value::Undefined)
    })?;
    define("__ferrous_now", |shared, _| {
        Ok((shared.started.elapsed().as_secs_f64() * 1000.0).into())
    })?;
    define("__ferrous_setTimer", |shared, args| {
        let id = args.first().and_then(Value::as_u32).ok_or("invalid timer id")?;
        let delay = args.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        let repeats = args.get(2).and_then(Value::as_bool).unwrap_or(false);
        shared.timers.borrow_mut().set(Instant::now(), id, delay, repeats);
        Ok(Value::Undefined)
    })?;
    define("__ferrous_clearTimer", |shared, args| {
        if let Some(id) = args.first().and_then(Value::as_u32) {
            shared.timers.borrow_mut().clear(id);
        }
        Ok(Value::Undefined)
    })?;
    define("__ferrous_modules", |shared, _| Ok(shared.describe_modules()))?;
    define("__ferrous_callModule", Shared::call_module)?;
    define("__ferrous_callModuleInBackground", Shared::call_module_in_background)
}
