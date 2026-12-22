//! The shadow tree: Rust's copy of what React has rendered.
//!
//! [`Tree::commit`] applies everything React changed in one go, lays the
//! result out, and compares it with what the host is showing to produce the
//! smallest useful batch of [`MountOp`]s.

use std::collections::{BTreeMap, HashMap};

use taffy::prelude::*;
use taffy::{TaffyTree, compute_leaf_layout};
use thiserror::Error;

use crate::mount::{Frame, HostKind, MountOp};
use crate::style::{self, TextStyle, Visual};
use crate::value::Value;

/// Identifies a node. Chosen by JavaScript and never reused.
pub type Tag = u32;

/// The tag of a surface's root view, which the host creates.
pub const ROOT: Tag = 0;

/// Deepest tree accepted. Layout is recursive, so this protects the stack.
pub const MAX_TREE_DEPTH: usize = 256;

const DEFAULT_FONT_SIZE: f32 = 14.0;

/// One change made by React.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Create a `View` or `Text`.
    Create {
        /// The new node.
        tag: Tag,
        /// `View` or `Text`.
        component: String,
        /// Its props.
        props: Value,
    },
    /// Create a piece of raw text, which must end up inside a `Text`.
    CreateText {
        /// The new node.
        tag: Tag,
        /// Its text.
        text: String,
    },
    /// Put `child` last in `parent`, moving it if it is already somewhere.
    Append {
        /// The container.
        parent: Tag,
        /// The node to add.
        child: Tag,
    },
    /// Put `child` just before `before`, moving it if it is already somewhere.
    InsertBefore {
        /// The container.
        parent: Tag,
        /// The node to add.
        child: Tag,
        /// An existing child of `parent`.
        before: Tag,
    },
    /// Destroy `child` and everything below it.
    Remove {
        /// The container.
        parent: Tag,
        /// The node to destroy.
        child: Tag,
    },
    /// Replace all props.
    Update {
        /// The node to change.
        tag: Tag,
        /// The complete new props.
        props: Value,
    },
    /// Replace raw text.
    UpdateText {
        /// The node to change.
        tag: Tag,
        /// The new text.
        text: String,
    },
    /// Hide a node without destroying it, as React does for suspended trees.
    SetHidden {
        /// The node to change.
        tag: Tag,
        /// Whether to hide it.
        hidden: bool,
    },
}

/// Why a commit was refused. The tree must not be used after this.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[allow(missing_docs, reason = "the messages say it")]
pub enum CommitError {
    #[error("malformed command {0}")]
    Malformed(String),
    #[error("node {0} does not exist")]
    UnknownNode(Tag),
    #[error("node {0} already exists")]
    DuplicateNode(Tag),
    #[error("node {child} is not a child of node {parent}")]
    NotAChild { parent: Tag, child: Tag },
    #[error("node {0} cannot be placed inside itself")]
    Cycle(Tag),
    #[error("component `{0}` does not exist")]
    UnknownComponent(String),
    #[error("text {0:?} must be rendered inside a <Text> component")]
    TextOutsideText(String),
    #[error("a <View> inside a <Text> is not supported yet")]
    ViewInsideText,
    #[error("raw text node {0} cannot have children")]
    ChildOfRawText(Tag),
    #[error("the tree is nested more than {MAX_TREE_DEPTH} levels deep")]
    TooDeep,
    #[error("the surface stopped working after an earlier error")]
    Poisoned,
}

impl Command {
    /// Decodes the wire form: an array starting with the opcode, which is the
    /// variant's position in the enum.
    pub fn from_value(value: &Value) -> Result<Command, CommitError> {
        Self::try_from_value(value).ok_or_else(|| {
            let mut text = format!("{value:?}");
            if let Some((end, _)) = text.char_indices().nth(200) {
                text.truncate(end);
            }
            CommitError::Malformed(text)
        })
    }

    fn try_from_value(value: &Value) -> Option<Command> {
        let items = value.as_array()?;
        let tag = |i: usize| items.get(i)?.as_u32();
        let text = |i: usize| Some(items.get(i)?.as_str()?.to_owned());
        Some(match tag(0)? {
            0 => {
                Command::Create { tag: tag(1)?, component: text(2)?, props: items.get(3)?.clone() }
            }
            1 => Command::CreateText { tag: tag(1)?, text: text(2)? },
            2 => Command::Append { parent: tag(1)?, child: tag(2)? },
            3 => Command::InsertBefore { parent: tag(1)?, child: tag(2)?, before: tag(3)? },
            4 => Command::Remove { parent: tag(1)?, child: tag(2)? },
            5 => Command::Update { tag: tag(1)?, props: items.get(2)?.clone() },
            6 => Command::UpdateText { tag: tag(1)?, text: text(2)? },
            7 => Command::SetHidden { tag: tag(1)?, hidden: items.get(2)?.as_bool()? },
            _ => return None,
        })
    }
}

/// A question for the platform: how big is this text?
#[derive(Clone, Copy, Debug)]
pub struct TextRequest<'a> {
    /// The same value the text widget gets as its props, so that measuring
    /// and drawing cannot disagree.
    pub content: &'a Value,
    /// Wrap at this width. `None` means do not wrap.
    pub max_width: Option<f32>,
}

/// Measures text the way the platform will draw it.
pub trait MeasureText {
    /// Returns width and height in density-independent pixels.
    fn measure_text(&mut self, request: TextRequest<'_>) -> (f32, f32);
}

impl<F: FnMut(TextRequest<'_>) -> (f32, f32)> MeasureText for F {
    fn measure_text(&mut self, request: TextRequest<'_>) -> (f32, f32) {
        self(request)
    }
}

/// The outcome of a successful commit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Commit {
    /// What the host must do.
    pub ops: Vec<MountOp>,
    /// Problems worth telling the developer about.
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    View,
    Text,
    RawText,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PointerEvents {
    #[default]
    Auto,
    None,
    BoxNone,
    BoxOnly,
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    parent: Option<Tag>,
    children: Vec<Tag>,
    raw_text: String,

    layout_style: Style,
    visual: Visual,
    text_style: TextStyle,
    number_of_lines: u32,
    pointer_events: PointerEvents,
    pressable: bool,
    /// Props the host needs that the core does not interpret.
    semantics: Vec<(String, Value)>,
    suspended: bool,

    layout_id: Option<NodeId>,
    style_dirty: bool,
    props_dirty: bool,
    /// This text or something inside it changed.
    text_dirty: bool,

    /// Host children in stacking order, for mounting and hit testing.
    stacked: Vec<Tag>,
    host_parent: Option<Tag>,
    /// The commit in which this was last part of the host tree.
    seen: u64,
    /// Left, top, right, bottom relative to the surface.
    bounds: [f32; 4],
}

impl Node {
    fn new(kind: Kind) -> Node {
        Node {
            kind,
            parent: None,
            children: Vec::new(),
            raw_text: String::new(),
            layout_style: style::default_layout(),
            visual: Visual::default(),
            text_style: TextStyle::default(),
            number_of_lines: 0,
            pointer_events: PointerEvents::Auto,
            pressable: false,
            semantics: Vec::new(),
            suspended: false,
            layout_id: None,
            style_dirty: true,
            props_dirty: true,
            text_dirty: true,
            stacked: Vec::new(),
            host_parent: None,
            seen: 0,
            bounds: [0.0; 4],
        }
    }

    fn is_hidden(&self) -> bool {
        self.suspended || self.visual.hidden
    }
}

/// What the host has for one node.
#[derive(Debug, Default)]
struct Mounted {
    children: Vec<Tag>,
    frame: Option<Frame>,
}

/// The text of a paragraph, kept with its layout node.
#[derive(Debug)]
struct Paragraph {
    content: Value,
    /// Results by wrapping width. Layout asks about the same few repeatedly.
    measured: Vec<(Option<u32>, (f32, f32))>,
}

/// The shadow tree of one surface.
#[derive(Debug)]
pub struct Tree {
    nodes: HashMap<Tag, Node>,
    layout: TaffyTree<Paragraph>,
    mounted: BTreeMap<Tag, Mounted>,
    width: f32,
    height: f32,
    scale: f32,
    commits: u64,
    poisoned: bool,
}

impl Tree {
    /// Creates an empty surface. `scale` is the number of physical pixels per
    /// density-independent pixel.
    pub fn new(width: f32, height: f32, scale: f32) -> Tree {
        let mut layout = TaffyTree::new();
        // Taffy would round to whole units. We round to physical pixels.
        layout.disable_rounding();
        let mut root = Node::new(Kind::View);
        root.props_dirty = false;
        let mut tree = Tree {
            nodes: HashMap::from([(ROOT, root)]),
            layout,
            mounted: BTreeMap::from([(ROOT, Mounted::default())]),
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            commits: 0,
            poisoned: false,
        };
        tree.resize(width, height, scale);
        tree
    }

    /// Changes the surface size. Takes effect at the next [`Tree::commit`],
    /// which may have no commands.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        let sane = |n: f32| if n.is_finite() { n.max(0.0) } else { 0.0 };
        self.width = sane(width);
        self.height = sane(height);
        self.scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if let Some(root) = self.nodes.get_mut(&ROOT) {
            root.layout_style.size = Size {
                width: Dimension::length(self.width),
                height: Dimension::length(self.height),
            };
            root.style_dirty = true;
        }
    }

    /// Applies React's changes and works out what the host must do.
    ///
    /// On error the tree is left half-changed, so every later commit fails.
    pub fn commit(
        &mut self,
        commands: impl IntoIterator<Item = Command>,
        measurer: &mut dyn MeasureText,
    ) -> Result<Commit, CommitError> {
        if self.poisoned {
            return Err(CommitError::Poisoned);
        }
        let result = self.try_commit(commands, measurer);
        self.poisoned = result.is_err();
        result
    }

    fn try_commit(
        &mut self,
        commands: impl IntoIterator<Item = Command>,
        measurer: &mut dyn MeasureText,
    ) -> Result<Commit, CommitError> {
        let mut warnings = Vec::new();
        for command in commands {
            self.apply(command, &mut warnings)?;
        }
        self.commits += 1;
        let order = self.host_order()?;
        self.sync_layout(&order);
        self.compute_layout(measurer);
        let frames = self.compute_frames(&order);
        let ops = self.diff(&order, &frames);
        Ok(Commit { ops, warnings })
    }

    // ---- Applying commands ----

    fn node(&self, tag: Tag) -> Result<&Node, CommitError> {
        self.nodes.get(&tag).ok_or(CommitError::UnknownNode(tag))
    }

    fn node_mut(&mut self, tag: Tag) -> Result<&mut Node, CommitError> {
        self.nodes.get_mut(&tag).ok_or(CommitError::UnknownNode(tag))
    }

    fn apply(&mut self, command: Command, warnings: &mut Vec<String>) -> Result<(), CommitError> {
        match command {
            Command::Create { tag, component, props } => {
                let kind = match component.as_str() {
                    "View" => Kind::View,
                    "Text" => Kind::Text,
                    _ => return Err(CommitError::UnknownComponent(component)),
                };
                self.create(tag, Node::new(kind))?;
                self.set_props(tag, &props, warnings)?;
            }
            Command::CreateText { tag, text } => {
                let mut node = Node::new(Kind::RawText);
                node.raw_text = text;
                self.create(tag, node)?;
            }
            Command::Append { parent, child } => self.insert(parent, child, None)?,
            Command::InsertBefore { parent, child, before } => {
                self.insert(parent, child, Some(before))?;
            }
            Command::Remove { parent, child } => {
                if self.node(child)?.parent != Some(parent) {
                    return Err(CommitError::NotAChild { parent, child });
                }
                self.detach(child);
                self.destroy(child);
            }
            Command::Update { tag, props } => {
                self.set_props(tag, &props, warnings)?;
                self.mark_text_dirty(tag);
            }
            Command::UpdateText { tag, text } => {
                self.node_mut(tag)?.raw_text = text;
                self.mark_text_dirty(tag);
            }
            Command::SetHidden { tag, hidden } => {
                let node = self.node_mut(tag)?;
                node.suspended = hidden;
                node.style_dirty = true;
                node.props_dirty = true;
                self.mark_text_dirty(tag);
            }
        }
        Ok(())
    }

    fn create(&mut self, tag: Tag, node: Node) -> Result<(), CommitError> {
        // A deleted tag is still mounted until the end of the commit. Reusing
        // it would confuse the old and the new node.
        if self.nodes.contains_key(&tag) || self.mounted.contains_key(&tag) {
            return Err(CommitError::DuplicateNode(tag));
        }
        self.nodes.insert(tag, node);
        Ok(())
    }

    fn insert(&mut self, parent: Tag, child: Tag, before: Option<Tag>) -> Result<(), CommitError> {
        match (self.node(parent)?.kind, self.node(child)?.kind) {
            (Kind::Text, Kind::View) => return Err(CommitError::ViewInsideText),
            (Kind::RawText, _) => return Err(CommitError::ChildOfRawText(parent)),
            _ => {}
        }
        let mut ancestor = Some(parent);
        while let Some(tag) = ancestor {
            if tag == child {
                return Err(CommitError::Cycle(child));
            }
            ancestor = self.node(tag)?.parent;
        }
        self.detach(child);
        let siblings = &mut self.node_mut(parent)?.children;
        let index = match before {
            None => siblings.len(),
            Some(before) => siblings
                .iter()
                .position(|tag| *tag == before)
                .ok_or(CommitError::NotAChild { parent, child: before })?,
        };
        siblings.insert(index, child);
        self.node_mut(child)?.parent = Some(parent);
        self.mark_text_dirty(parent);
        Ok(())
    }

    fn detach(&mut self, child: Tag) {
        let Some(parent) = self.nodes.get_mut(&child).and_then(|node| node.parent.take()) else {
            return;
        };
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.children.retain(|tag| *tag != child);
        }
        self.mark_text_dirty(parent);
    }

    fn destroy(&mut self, tag: Tag) {
        let mut pending = vec![tag];
        while let Some(tag) = pending.pop() {
            if let Some(mut node) = self.nodes.remove(&tag) {
                pending.append(&mut node.children);
                self.drop_layout(node.layout_id);
            }
        }
    }

    fn drop_layout(&mut self, id: Option<NodeId>) {
        if let Some(id) = id {
            self.layout.remove(id).expect("layout ids are live while a node holds them");
        }
    }

    /// Marks a text and every text enclosing it, up to the paragraph.
    fn mark_text_dirty(&mut self, tag: Tag) {
        let mut next = Some(tag);
        while let Some(node) = next.and_then(|tag| self.nodes.get_mut(&tag)) {
            if node.kind == Kind::View {
                break;
            }
            node.text_dirty = true;
            next = node.parent;
        }
    }

    fn set_props(
        &mut self,
        tag: Tag,
        props: &Value,
        warnings: &mut Vec<String>,
    ) -> Result<(), CommitError> {
        if tag == ROOT {
            return Err(CommitError::UnknownNode(ROOT));
        }
        let node = self.node_mut(tag)?;
        let parsed = style::parse(props.get("style").unwrap_or(&Value::Undefined));
        warnings.extend(parsed.warnings);
        node.layout_style = parsed.layout;
        node.visual = parsed.visual;
        node.text_style = parsed.text;
        node.number_of_lines = 0;
        node.pointer_events = PointerEvents::Auto;
        node.pressable = false;
        node.semantics.clear();
        node.style_dirty = true;
        node.props_dirty = true;

        let Value::Object(entries) = props else {
            if !props.is_nullish() {
                warnings.push(format!("props must be an object, got {}", props.type_name()));
            }
            return Ok(());
        };
        for (key, value) in entries {
            if value.is_nullish() {
                continue;
            }
            let valid = match key.as_str() {
                "style" => true,
                "numberOfLines" => value.as_u32().map(|n| node.number_of_lines = n).is_some(),
                "pressable" => value.as_bool().map(|b| node.pressable = b).is_some(),
                "pointerEvents" => {
                    let parsed = match value.as_str() {
                        Some("auto") => Some(PointerEvents::Auto),
                        Some("none") => Some(PointerEvents::None),
                        Some("box-none") => Some(PointerEvents::BoxNone),
                        Some("box-only") => Some(PointerEvents::BoxOnly),
                        _ => None,
                    };
                    parsed.map(|p| node.pointer_events = p).is_some()
                }
                "testID" | "accessibilityLabel" | "accessibilityHint" | "accessibilityRole" => {
                    let valid = value.as_str().is_some();
                    if valid {
                        node.semantics.push((key.clone(), value.clone()));
                    }
                    valid
                }
                "accessible" | "disabled" => {
                    let valid = value.as_bool().is_some();
                    if valid {
                        node.semantics.push((key.clone(), value.clone()));
                    }
                    valid
                }
                _ => {
                    warnings.push(format!("prop `{key}` is not supported"));
                    continue;
                }
            };
            if !valid {
                warnings.push(format!("invalid value for prop `{key}`"));
            }
        }
        Ok(())
    }

    // ---- Layout ----

    /// Lists the nodes that have a widget, parents first, and refreshes the
    /// host-tree links between them.
    fn host_order(&mut self) -> Result<Vec<Tag>, CommitError> {
        let mut order = Vec::with_capacity(self.nodes.len());
        let mut pending = vec![(ROOT, None, 0usize)];
        while let Some((tag, host_parent, depth)) = pending.pop() {
            if depth > MAX_TREE_DEPTH {
                return Err(CommitError::TooDeep);
            }
            let node = &self.nodes[&tag];
            let mut stacked = Vec::new();
            if node.kind == Kind::View {
                for child in &node.children {
                    let child_node = &self.nodes[child];
                    if child_node.kind == Kind::RawText {
                        return Err(CommitError::TextOutsideText(child_node.raw_text.clone()));
                    }
                    pending.push((*child, Some(tag), depth + 1));
                }
                stacked.clone_from(&node.children);
                // Stable, so equal elements stay in document order.
                stacked.sort_by_key(|child| self.nodes[child].visual.z_index);
            }
            let commits = self.commits;
            let node = self.nodes.get_mut(&tag).expect("just read");
            node.stacked = stacked;
            node.host_parent = host_parent;
            node.seen = commits;
            order.push(tag);
        }
        // `pending` is a stack, so siblings came out last to first. That is
        // fine: only parents-before-children matters here.
        Ok(order)
    }

    /// Brings the layout engine's tree in line with ours.
    fn sync_layout(&mut self, order: &[Tag]) {
        // Children first, so that they exist when their parent links them.
        for &tag in order.iter().rev() {
            let node = self.nodes.get_mut(&tag).expect("order lists live nodes");
            let id = match node.layout_id {
                Some(id) => id,
                None => {
                    let id = self.layout.new_leaf(Style::DEFAULT).expect("new_leaf cannot fail");
                    *node.layout_id.insert(id)
                }
            };
            if std::mem::take(&mut node.style_dirty) {
                let mut style = node.layout_style.clone();
                if node.suspended {
                    style.display = Display::None;
                }
                self.layout.set_style(id, style).expect("live layout id");
            }
            match node.kind {
                Kind::View => {
                    let children: Vec<NodeId> = self.nodes[&tag]
                        .children
                        .iter()
                        .map(|child| self.nodes[child].layout_id.expect("children come first"))
                        .collect();
                    if self.layout.children(id).expect("live layout id") != children {
                        self.layout.set_children(id, &children).expect("live layout ids");
                    }
                }
                Kind::Text if node.text_dirty => self.sync_paragraph(tag, id),
                Kind::Text => {}
                Kind::RawText => unreachable!("raw text has no widget"),
            }
        }
    }

    fn sync_paragraph(&mut self, tag: Tag, id: NodeId) {
        let mut spans: Vec<(TextStyle, String)> = Vec::new();
        let mut nested = Vec::new();
        let base = TextStyle { font_size: Some(DEFAULT_FONT_SIZE), ..TextStyle::default() };
        let mut pending = vec![(tag, base)];
        while let Some((current, inherited)) = pending.pop() {
            let node = self.nodes.get_mut(&current).expect("children are live");
            node.text_dirty = false;
            if current != tag {
                nested.push(node.layout_id.take());
                if node.is_hidden() {
                    continue;
                }
            }
            if node.kind == Kind::RawText {
                match spans.last_mut() {
                    // `{count} items` arrives as two texts. Drawing them as
                    // one keeps shaping and kerning right.
                    Some((style, text)) if *style == inherited => text.push_str(&node.raw_text),
                    _ => spans.push((inherited, node.raw_text.clone())),
                }
                continue;
            }
            let style = node.text_style.inherit(&inherited);
            pending.extend(node.children.iter().rev().map(|child| (*child, style.clone())));
        }
        // A text that used to be on its own may have moved inside this one.
        for layout_id in nested {
            self.drop_layout(layout_id);
        }

        let node = self.nodes.get_mut(&tag).expect("caller has it");
        let mut content = vec![(
            "spans".to_owned(),
            Value::Array(
                spans
                    .into_iter()
                    .filter(|(_, text)| !text.is_empty())
                    .map(|(style, text)| span_value(style, text))
                    .collect(),
            ),
        )];
        if let Some(align) = node.text_style.align {
            content.push(("align".to_owned(), align.into()));
        }
        if node.number_of_lines > 0 {
            content.push(("numberOfLines".to_owned(), node.number_of_lines.into()));
        }
        let content = Value::Object(content);
        let unchanged = self.layout.get_node_context(id).is_some_and(|p| p.content == content);
        if !unchanged {
            node.props_dirty = true;
            let paragraph = Paragraph { content, measured: Vec::new() };
            self.layout.set_node_context(id, Some(paragraph)).expect("live layout id");
            self.layout.mark_dirty(id).expect("live layout id");
        }
    }

    fn compute_layout(&mut self, measurer: &mut dyn MeasureText) {
        let root = self.nodes[&ROOT].layout_id.expect("sync_layout ran");
        let available = Size {
            width: AvailableSpace::Definite(self.width),
            height: AvailableSpace::Definite(self.height),
        };
        let scale = self.scale;
        self.layout
            .compute_layout_with_measure(root, available, |inputs, _, paragraph, style| {
                compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, available| match paragraph {
                        Some(paragraph) => {
                            measure_paragraph(paragraph, known, available, scale, measurer)
                        }
                        None => Size::ZERO,
                    },
                )
            })
            .expect("the root has a layout node");
    }

    /// Aligns every frame to the pixel grid and records absolute bounds.
    fn compute_frames(&mut self, order: &[Tag]) -> Vec<Frame> {
        let scale = self.scale;
        let snap = |n: f32| (n * scale).round() / scale;
        order
            .iter()
            .map(|tag| {
                let node = &self.nodes[tag];
                let layout = self.layout.unrounded_layout(node.layout_id.expect("sync_layout ran"));
                let [parent_x, parent_y, ..] =
                    node.host_parent.map_or([0.0; 4], |parent| self.nodes[&parent].bounds);
                let left = parent_x + layout.location.x;
                let top = parent_y + layout.location.y;
                let bounds = [left, top, left + layout.size.width, top + layout.size.height];
                // Edges are rounded, not sizes, so that neighbours that touch
                // in the layout also touch on screen.
                let (x, y) = (snap(left), snap(top));
                let far = |edge: f32, start: f32| match node.kind {
                    // Rounding a paragraph down could clip or re-wrap it.
                    Kind::Text => start + ceil_to_pixel(edge - start, scale),
                    _ => snap(edge),
                };
                let insets = [
                    layout.padding.top + layout.border.top,
                    layout.padding.right + layout.border.right,
                    layout.padding.bottom + layout.border.bottom,
                    layout.padding.left + layout.border.left,
                ];
                let frame = Frame {
                    x: x - snap(parent_x),
                    y: y - snap(parent_y),
                    width: far(bounds[2], x) - x,
                    height: far(bounds[3], y) - y,
                    insets,
                };
                self.nodes.get_mut(tag).expect("just read").bounds = bounds;
                frame
            })
            .collect()
    }

    // ---- Diffing ----

    fn diff(&mut self, order: &[Tag], frames: &[Frame]) -> Vec<MountOp> {
        let mut ops = Vec::new();
        let commits = self.commits;
        let nodes = &self.nodes;
        let alive = |tag: Tag| nodes.get(&tag).filter(|node| node.seen == commits);

        // Everything that leaves goes first, so no widget ever has two parents.
        let mut dead = Vec::new();
        for (&parent, mounted) in &mut self.mounted {
            let parent_alive = alive(parent).is_some();
            if !parent_alive {
                dead.push(parent);
            }
            mounted.children.retain(|&child| {
                let node = alive(child);
                let stays = parent_alive && node.is_some_and(|n| n.host_parent == Some(parent));
                // When both are gone, removing the topmost one is enough.
                if !stays && (parent_alive || node.is_some()) {
                    ops.push(MountOp::Remove { parent, tag: child });
                }
                stays
            });
        }
        for tag in dead {
            self.mounted.remove(&tag);
            ops.push(MountOp::Delete { tag });
        }

        for &tag in order {
            let node = self.nodes.get_mut(&tag).expect("order lists live nodes");
            self.mounted.entry(tag).or_insert_with(|| {
                let kind = match node.kind {
                    Kind::Text => HostKind::Text,
                    _ => HostKind::View,
                };
                ops.push(MountOp::Create { tag, kind });
                Mounted::default()
            });
            if std::mem::take(&mut node.props_dirty) {
                let text = node
                    .layout_id
                    .and_then(|id| self.layout.get_node_context(id))
                    .map(|paragraph| &paragraph.content);
                ops.push(MountOp::Update { tag, props: host_props(node, text) });
            }
        }

        for &tag in order {
            let wanted = &self.nodes[&tag].stacked;
            let current = &mut self.mounted.get_mut(&tag).expect("mounted above").children;
            for (index, &child) in wanted.iter().enumerate() {
                if current.get(index) == Some(&child) {
                    continue;
                }
                if let Some(old) = current.iter().position(|&tag| tag == child) {
                    current.remove(old);
                    ops.push(MountOp::Remove { parent: tag, tag: child });
                }
                current.insert(index, child);
                ops.push(MountOp::Insert { parent: tag, index: index as u32, tag: child });
            }
            debug_assert_eq!(current, wanted);
        }

        for (&tag, &frame) in order.iter().zip(frames) {
            let mounted = self.mounted.get_mut(&tag).expect("mounted above");
            // The host sizes the root view itself.
            if tag != ROOT && mounted.frame != Some(frame) {
                mounted.frame = Some(frame);
                ops.push(MountOp::SetFrame { tag, frame });
            }
        }
        ops
    }

    // ---- Queries ----

    /// Left, top, right and bottom relative to the surface, as of the last
    /// commit.
    pub fn bounds(&self, tag: Tag) -> Option<[f32; 4]> {
        self.nodes.get(&tag).filter(|node| node.layout_id.is_some()).map(|node| node.bounds)
    }

    /// Whether the point is inside the node, or within `slop` of it.
    pub fn contains(&self, tag: Tag, x: f32, y: f32, slop: f32) -> bool {
        self.bounds(tag).is_some_and(|[left, top, right, bottom]| {
            x >= left - slop && x < right + slop && y >= top - slop && y < bottom + slop
        })
    }

    /// Whether the node exists and accepts presses.
    pub fn is_pressable(&self, tag: Tag) -> bool {
        self.nodes.get(&tag).is_some_and(|node| node.pressable)
    }

    /// The pressable that a touch at this point belongs to.
    pub fn pressable_at(&self, x: f32, y: f32) -> Option<Tag> {
        let mut next = self.hit_test(ROOT, x, y);
        while let Some(tag) = next {
            let node = self.nodes.get(&tag)?;
            if node.pressable {
                return Some(tag);
            }
            next = node.parent;
        }
        None
    }

    /// The deepest, topmost node at this point. Depth is limited by
    /// [`MAX_TREE_DEPTH`], so recursion is safe.
    fn hit_test(&self, tag: Tag, x: f32, y: f32) -> Option<Tag> {
        let node = self.nodes.get(&tag)?;
        if node.is_hidden() || node.pointer_events == PointerEvents::None {
            return None;
        }
        let inside = self.contains(tag, x, y, 0.0);
        if node.visual.clip && !inside {
            return None;
        }
        if node.pointer_events != PointerEvents::BoxOnly
            && let Some(hit) =
                node.stacked.iter().rev().find_map(|child| self.hit_test(*child, x, y))
        {
            return Some(hit);
        }
        (inside && node.pointer_events != PointerEvents::BoxNone).then_some(tag)
    }
}

fn ceil_to_pixel(n: f32, scale: f32) -> f32 {
    // The tolerance keeps float noise from adding a whole pixel.
    (n * scale - 0.01).ceil() / scale
}

fn measure_paragraph(
    paragraph: &mut Paragraph,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
    scale: f32,
    measurer: &mut dyn MeasureText,
) -> Size<f32> {
    let max_width = known.width.or(match available.width {
        AvailableSpace::Definite(width) => Some(width.max(0.0)),
        AvailableSpace::MinContent => Some(0.0),
        AvailableSpace::MaxContent => None,
    });
    let key = max_width.map(f32::to_bits);
    let cached = paragraph.measured.iter().find(|(k, _)| *k == key).map(|(_, size)| *size);
    let (width, height) = cached.unwrap_or_else(|| {
        let request = TextRequest { content: &paragraph.content, max_width };
        let (width, height) = measurer.measure_text(request);
        let sane =
            |n: f32| if n.is_finite() { ceil_to_pixel(n.max(0.0), scale).max(0.0) } else { 0.0 };
        let size = (sane(width), sane(height));
        if paragraph.measured.len() >= 8 {
            paragraph.measured.remove(0);
        }
        paragraph.measured.push((key, size));
        size
    });
    Size { width: known.width.unwrap_or(width), height: known.height.unwrap_or(height) }
}

fn span_value(style: TextStyle, text: String) -> Value {
    let mut span = vec![("text".to_owned(), Value::String(text))];
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            span.push((key.to_owned(), value));
        }
    };
    put("color", style.color.map(Value::from));
    put("fontSize", style.font_size.map(Value::from));
    put("fontWeight", style.font_weight.map(Value::from));
    put("fontFamily", style.font_family.map(Value::from));
    put("lineHeight", style.line_height.map(Value::from));
    put("letterSpacing", style.letter_spacing.map(Value::from));
    let flag = |set: Option<bool>| set.filter(|on| *on).map(Value::from);
    put("italic", flag(style.italic));
    put("underline", flag(style.underline));
    put("strike", flag(style.strike));
    Value::Object(span)
}

/// Everything a widget needs to draw itself. Defaults are left out.
fn host_props(node: &Node, text: Option<&Value>) -> Value {
    let mut props = Vec::new();
    let mut put = |key: &str, value: Value| props.push((key.to_owned(), value));
    let visual = &node.visual;
    let four = |sides: [f32; 4]| Value::Array(sides.map(Value::from).to_vec());
    if let Some(color) = visual.background_color {
        put("backgroundColor", color.into());
    }
    if visual.border_width != [0.0; 4] {
        put("borderWidth", four(visual.border_width));
        put("borderColor", visual.border_color.unwrap_or(0xff00_0000).into());
    }
    if visual.border_radius != [0.0; 4] {
        put("borderRadius", four(visual.border_radius));
    }
    if let Some(opacity) = visual.opacity {
        put("opacity", opacity.into());
    }
    if visual.clip {
        put("clip", true.into());
    }
    if node.is_hidden() {
        put("hidden", true.into());
    }
    if node.pressable {
        put("pressable", true.into());
    }
    for (key, value) in &node.semantics {
        put(key, value.clone());
    }
    if let Some(Value::Object(text)) = text {
        for (key, value) in text {
            put(key, value.clone());
        }
    }
    Value::Object(props)
}
