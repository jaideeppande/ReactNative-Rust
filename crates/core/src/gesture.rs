//! Turns raw touches into press events.
//!
//! This lives in the core rather than in each host, so that presses behave
//! identically on every platform and can be tested without a device.

use crate::tree::{Tag, Tree};
use crate::value::Value;

/// How far a finger may leave a pressed element, in density-independent
/// pixels, before the press is suspended.
const RETENTION: f32 = 20.0;

/// The stage of a touch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    /// A finger went down.
    Begin,
    /// It moved.
    Move,
    /// It was lifted.
    End,
    /// The system took over, for example to scroll.
    Cancel,
}

/// One change to one finger, relative to the surface's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// Identifies the finger until it is lifted.
    pub id: u32,
    /// What happened.
    pub phase: TouchPhase,
    /// In density-independent pixels.
    pub x: f32,
    /// In density-independent pixels.
    pub y: f32,
}

/// An event for a React component.
#[derive(Clone, Debug, PartialEq)]
pub struct UiEvent {
    /// The element it is for.
    pub tag: Tag,
    /// The event's name, such as `press`.
    pub name: &'static str,
    /// The `nativeEvent` that handlers receive.
    pub payload: Value,
}

#[derive(Debug)]
struct ActivePress {
    touch: u32,
    tag: Tag,
    inside: bool,
}

/// Recognizes presses. Tracks one press at a time; extra fingers are ignored.
#[derive(Debug, Default)]
pub struct PressRecognizer {
    active: Option<ActivePress>,
}

impl PressRecognizer {
    /// Feeds one touch and returns the events it causes, in order.
    pub fn handle(&mut self, tree: &Tree, touch: Touch) -> Vec<UiEvent> {
        let mut events = Vec::new();
        if touch.phase == TouchPhase::Begin {
            if self.active.is_none()
                && let Some(tag) = tree.pressable_at(touch.x, touch.y)
            {
                self.active = Some(ActivePress { touch: touch.id, tag, inside: true });
                events.push(event(tree, tag, "pressIn", touch));
            }
            return events;
        }

        let Some(press) = self.active.as_mut().filter(|press| press.touch == touch.id) else {
            return events;
        };
        let tag = press.tag;
        // The element may have been removed or disabled while pressed.
        if !tree.is_pressable(tag) {
            self.active = None;
            return events;
        }
        let was_inside = press.inside;
        match touch.phase {
            TouchPhase::Begin => unreachable!("handled above"),
            TouchPhase::Move => {
                press.inside = tree.contains(tag, touch.x, touch.y, RETENTION);
                match (was_inside, press.inside) {
                    (true, false) => events.push(event(tree, tag, "pressOut", touch)),
                    (false, true) => events.push(event(tree, tag, "pressIn", touch)),
                    _ => {}
                }
            }
            TouchPhase::End => {
                self.active = None;
                if was_inside {
                    events.push(event(tree, tag, "pressOut", touch));
                    // The last move may have been outside without a separate
                    // move event for it.
                    if tree.contains(tag, touch.x, touch.y, RETENTION) {
                        events.push(event(tree, tag, "press", touch));
                    }
                }
            }
            TouchPhase::Cancel => {
                self.active = None;
                if was_inside {
                    events.push(event(tree, tag, "pressOut", touch));
                }
            }
        }
        events
    }
}

/// The press caused by a screen reader or keyboard rather than a finger.
/// `None` if the element cannot be pressed.
pub fn activate(tree: &Tree, tag: Tag) -> Option<UiEvent> {
    let [left, top, right, bottom] = tree.bounds(tag).filter(|_| tree.is_pressable(tag))?;
    let center =
        Touch { id: 0, phase: TouchPhase::End, x: (left + right) / 2.0, y: (top + bottom) / 2.0 };
    Some(event(tree, tag, "press", center))
}

fn event(tree: &Tree, tag: Tag, name: &'static str, touch: Touch) -> UiEvent {
    let [left, top, ..] = tree.bounds(tag).unwrap_or_default();
    UiEvent {
        tag,
        name,
        payload: Value::object([
            ("pageX", touch.x.into()),
            ("pageY", touch.y.into()),
            ("locationX", (touch.x - left).into()),
            ("locationY", (touch.y - top).into()),
        ]),
    }
}
