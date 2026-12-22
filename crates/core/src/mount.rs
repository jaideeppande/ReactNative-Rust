//! The instructions a host carries out to make its widgets match the tree.
//!
//! A commit produces one ordered batch. Hosts apply it on their UI thread, in
//! order, without knowing anything about React or layout.

use crate::tree::Tag;
use crate::value::Value;

/// Which widget to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// A container that can paint a background and border.
    View,
    /// A paragraph of styled text. Never has children.
    Text,
}

impl HostKind {
    fn name(self) -> &'static str {
        match self {
            HostKind::View => "view",
            HostKind::Text => "text",
        }
    }
}

/// A position relative to the parent, plus content insets, all in
/// density-independent pixels aligned to the device's pixel grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// Distance from the parent's left edge.
    pub x: f32,
    /// Distance from the parent's top edge.
    pub y: f32,
    /// Width, including padding and border.
    pub width: f32,
    /// Height, including padding and border.
    pub height: f32,
    /// Padding plus border: top, right, bottom, left.
    pub insets: [f32; 4],
}

/// One instruction.
#[derive(Clone, Debug, PartialEq)]
pub enum MountOp {
    /// Create a widget. It is not in the hierarchy yet.
    Create {
        /// The new widget.
        tag: Tag,
        /// What to create.
        kind: HostKind,
    },
    /// Replace all props of a widget. Anything absent returns to its default.
    Update {
        /// The widget to change.
        tag: Tag,
        /// The complete new props.
        props: Value,
    },
    /// Put a widget that has no parent into `parent` at `index`.
    Insert {
        /// The container.
        parent: Tag,
        /// Position among the container's children at this point in the batch.
        index: u32,
        /// The widget to insert.
        tag: Tag,
    },
    /// Take a widget out of its parent. It may be inserted again later.
    Remove {
        /// The container.
        parent: Tag,
        /// The widget to take out.
        tag: Tag,
    },
    /// Forget a widget for good. Its tag is never used again. It is already
    /// off screen, but may still be inside another widget that is about to be
    /// deleted too.
    Delete {
        /// The widget to forget.
        tag: Tag,
    },
    /// Move and resize a widget.
    SetFrame {
        /// The widget to move.
        tag: Tag,
        /// Its new frame.
        frame: Frame,
    },
}

impl MountOp {
    /// The wire form: an array starting with the opcode, which is the
    /// variant's position in this enum.
    pub fn to_value(&self) -> Value {
        let items = match self {
            MountOp::Create { tag, kind } => vec![0.into(), (*tag).into(), kind.name().into()],
            MountOp::Update { tag, props } => vec![1.into(), (*tag).into(), props.clone()],
            MountOp::Insert { parent, index, tag } => {
                vec![2.into(), (*parent).into(), (*index).into(), (*tag).into()]
            }
            MountOp::Remove { parent, tag } => vec![3.into(), (*parent).into(), (*tag).into()],
            MountOp::Delete { tag } => vec![4.into(), (*tag).into()],
            MountOp::SetFrame { tag, frame } => {
                let Frame { x, y, width, height, insets: [t, r, b, l] } = *frame;
                let mut items = vec![5.into(), (*tag).into()];
                items.extend([x, y, width, height, t, r, b, l].map(Value::from));
                items
            }
        };
        Value::Array(items)
    }
}

/// Encodes a batch for a host.
pub fn encode_batch(ops: &[MountOp]) -> Vec<u8> {
    Value::Array(ops.iter().map(MountOp::to_value).collect()).encode()
}
