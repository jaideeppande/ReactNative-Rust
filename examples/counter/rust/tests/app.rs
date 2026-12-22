//! Runs the real app, bundled by Metro, in the real engine. Only the widgets
//! are simulated.
//!
//! Needs `npm run bundle` first.
#![allow(missing_docs)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferrous_native::{
    Engine, Handle, Host, LogLevel, SurfaceSize, Touch, TouchPhase, Value, channel,
};

const SURFACE: u32 = 1;
const SIZE: SurfaceSize = SurfaceSize { width: 400.0, height: 800.0, scale: 2.0 };

#[derive(Default)]
struct Widget {
    parent: Option<u32>,
    children: Vec<u32>,
    props: Value,
    frame: [f32; 4],
}

/// Remembers widgets the way a platform would.
#[derive(Default)]
struct FakeScreen {
    widgets: Mutex<BTreeMap<u32, Widget>>,
    problems: Mutex<Vec<String>>,
}

impl Host for FakeScreen {
    fn mount(&self, surface: u32, batch: &[u8]) {
        assert_eq!(surface, SURFACE);
        let mut widgets = self.widgets.lock().unwrap();
        widgets.entry(0).or_default();
        for op in Value::decode(batch).unwrap().as_array().unwrap() {
            let op = op.as_array().unwrap();
            let id = |i: usize| op[i].as_u32().unwrap();
            match id(0) {
                0 => assert!(widgets.insert(id(1), Widget::default()).is_none()),
                1 => widgets.get_mut(&id(1)).unwrap().props = op[2].clone(),
                2 => {
                    widgets.get_mut(&id(1)).unwrap().children.insert(id(2) as usize, id(3));
                    widgets.get_mut(&id(3)).unwrap().parent = Some(id(1));
                }
                3 => {
                    widgets.get_mut(&id(1)).unwrap().children.retain(|child| *child != id(2));
                    widgets.get_mut(&id(2)).unwrap().parent = None;
                }
                4 => drop(widgets.remove(&id(1)).unwrap()),
                5 => {
                    let frame = std::array::from_fn(|i| op[i + 2].as_f64().unwrap() as f32);
                    widgets.get_mut(&id(1)).unwrap().frame = frame;
                }
                other => panic!("unknown operation {other}"),
            }
        }
    }

    fn measure_text(&self, content: &[u8], max_width: Option<f32>) -> (f32, f32) {
        let text = text_of(&Value::decode(content).unwrap());
        (max_width.unwrap_or(f32::MAX).min(text.chars().count() as f32 * 8.0), 20.0)
    }

    fn log(&self, level: LogLevel, message: &str) {
        eprintln!("[{level:?}] {message}");
        if matches!(level, LogLevel::Warning | LogLevel::Error) {
            self.problems.lock().unwrap().push(message.to_owned());
        }
    }

    fn error(&self, message: &str, stack: &str) {
        eprintln!("{message}\n{stack}");
        self.problems.lock().unwrap().push(message.to_owned());
    }
}

fn text_of(props: &Value) -> String {
    let spans = props.get("spans").and_then(Value::as_array).unwrap_or_default();
    spans.iter().filter_map(|span| span.get("text")?.as_str()).collect()
}

struct App {
    engine: Engine,
    handle: Handle,
    screen: Arc<FakeScreen>,
}

impl App {
    fn start(name: &str) -> App {
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist/main.hbc");
        let code = std::fs::read(&bundle).expect("run `npm run bundle` first");
        let screen = Arc::new(FakeScreen::default());
        let (handle, inbox) = channel();
        let engine =
            Engine::new(screen.clone(), counter::modules(), handle.clone(), inbox).unwrap();
        handle.load(code, "main.js");
        handle.start_surface(SURFACE, name, Value::object::<String>([]), SIZE);
        let mut app = App { engine, handle, screen };
        app.settle();
        app
    }

    fn settle(&mut self) {
        assert!(self.engine.run_until_idle(Duration::from_secs(10)), "never became idle");
    }

    fn find(&self, prop: &str, value: &str) -> Option<u32> {
        let widgets = self.screen.widgets.lock().unwrap();
        widgets
            .iter()
            .find(|(_, widget)| widget.props.get(prop).and_then(Value::as_str) == Some(value))
            .map(|(tag, _)| *tag)
    }

    fn text(&self, test_id: &str) -> String {
        let tag = self.find("testID", test_id).unwrap_or_else(|| panic!("no {test_id}"));
        text_of(&self.screen.widgets.lock().unwrap()[&tag].props)
    }

    fn center(&self, tag: u32) -> (f32, f32) {
        let widgets = self.screen.widgets.lock().unwrap();
        let [_, _, width, height] = widgets[&tag].frame;
        let (mut x, mut y) = (width / 2.0, height / 2.0);
        let mut next = Some(tag);
        while let Some(widget) = next.map(|tag| &widgets[&tag]) {
            x += widget.frame[0];
            y += widget.frame[1];
            next = widget.parent;
        }
        (x, y)
    }

    fn tap(&mut self, label: &str) {
        let tag = self.find("accessibilityLabel", label).expect("the button exists");
        let (x, y) = self.center(tag);
        for phase in [TouchPhase::Begin, TouchPhase::End] {
            self.handle.touch(SURFACE, Touch { id: 0, phase, x, y });
        }
        self.settle();
    }

    fn assert_no_problems(&self) {
        assert_eq!(*self.screen.problems.lock().unwrap(), Vec::<String>::new());
    }
}

#[test]
fn counting_works() {
    let mut app = App::start("Counter");
    assert_eq!(app.text("count"), "0");
    assert_eq!(app.text("caption"), "0 is not prime, says Rust");
    for _ in 0..3 {
        app.tap("Increase");
    }
    assert_eq!(app.text("count"), "3");
    assert_eq!(app.text("caption"), "3 is prime, says Rust");
    app.tap("Decrease");
    assert_eq!(app.text("count"), "2");
    app.assert_no_problems();
}

#[test]
fn background_modules_resolve_and_reject() {
    let mut app = App::start("Counter");
    app.tap("Find prime");
    assert_eq!(app.text("answer"), "There is no prime number 0");
    for _ in 0..5 {
        app.tap("Increase");
    }
    app.tap("Find prime");
    assert_eq!(app.text("answer"), "Prime number 5 is 11");
    app.assert_no_problems();
}

#[test]
fn a_finger_held_down_highlights_the_button() {
    let mut app = App::start("Counter");
    let button = app.find("accessibilityLabel", "Increase").unwrap();
    let color = |app: &App| {
        let widgets = app.screen.widgets.lock().unwrap();
        widgets[&button].props.get("backgroundColor").and_then(Value::as_u32).unwrap()
    };
    let (x, y) = app.center(button);
    app.handle.touch(SURFACE, Touch { id: 0, phase: TouchPhase::Begin, x, y });
    app.settle();
    assert_eq!(color(&app), 0xff8a_3b12);
    app.handle.touch(SURFACE, Touch { id: 0, phase: TouchPhase::Cancel, x, y });
    app.settle();
    assert_eq!(color(&app), 0xffb7_410e);
    assert_eq!(app.text("count"), "0");
}

#[test]
fn screen_readers_can_press() {
    let mut app = App::start("Counter");
    let button = app.find("accessibilityLabel", "Increase").unwrap();
    app.handle.activate(SURFACE, button);
    app.settle();
    assert_eq!(app.text("count"), "1");
}

#[test]
fn rotating_and_stopping() {
    let mut app = App::start("Counter");
    app.handle.resize_surface(SURFACE, SurfaceSize { width: 800.0, height: 400.0, scale: 2.0 });
    app.settle();
    let screen = app.screen.widgets.lock().unwrap()[&0].children[0];
    assert_eq!(app.screen.widgets.lock().unwrap()[&screen].frame, [0.0, 0.0, 800.0, 400.0]);
    app.handle.stop_surface(SURFACE);
    app.settle();
    assert_eq!(app.screen.widgets.lock().unwrap().len(), 1, "only the root is left");
    app.assert_no_problems();
}

#[test]
fn an_unknown_app_is_a_clear_error() {
    let app = App::start("Conter");
    let problems = app.screen.problems.lock().unwrap();
    assert!(problems[0].contains("No app is registered as 'Conter'"), "{problems:?}");
    assert!(problems[0].contains("'Counter'"), "{problems:?}");
}
