//! Platform-independent core of Ferrous Native.
//!
//! Data flows one way through this crate:
//!
//! ```text
//! React commit -> Command list -> Tree -> layout -> diff -> MountOp batch -> host widgets
//! ```
//!
//! Nothing here knows about JavaScript, Android or iOS, and nothing here is
//! `unsafe`, so all of it can be tested on any machine.

#![forbid(unsafe_code)]

pub mod color;
pub mod gesture;
pub mod module;
pub mod mount;
pub mod style;
pub mod tree;
pub mod value;

pub use gesture::{PressRecognizer, Touch, TouchPhase, UiEvent};
pub use module::{Module, ModuleError, ModuleSpec};
pub use mount::MountOp;
pub use tree::{Command, CommitError, MeasureText, Tag, TextRequest, Tree};
pub use value::{DecodeError, Value};
