//! Behavior of the shadow tree, checked through a mock host.
#![allow(missing_docs)]

use std::collections::BTreeMap;

use ferrous_native_core::mount::Frame;
use ferrous_native_core::tree::{Commit, ROOT};
use ferrous_native_core::{
    Command, CommitError, MountOp, PressRecognizer, Tag, TextRequest, Touch, TouchPhase, Tree,
    Value, gesture,
};
use proptest::prelude::*;

/// Applies batches as strictly as a real host would.
#[derive(Default)]
struct Host {
    widgets: BTreeMap<Tag, Widget>,
}

#[derive(Debug, Default)]
struct Widget {
    parent: Option<Tag>,
    children: Vec<Tag>,
    props: Value,
    frame: Option<Frame>,
}

impl Host {
    fn new() -> Host {
        Host { widgets: BTreeMap::from([(ROOT, Widget::default())]) }
    }

    fn apply(&mut self, ops: &[MountOp]) {
        for op in ops {
            match op {
                MountOp::Create { tag, .. } => {
                    assert!(
                        self.widgets.insert(*tag, Widget::default()).is_none(),
                        "{tag} created twice"
                    );
                }
                MountOp::Update { tag, props } => self.get(*tag).props = props.clone(),
                MountOp::Insert { parent, index, tag } => {
                    assert_eq!(self.get(*tag).parent, None, "{tag} already has a parent");
                    self.get(*tag).parent = Some(*parent);
                    self.get(*parent).children.insert(*index as usize, *tag);
                }
                MountOp::Remove { parent, tag } => {
                    assert_eq!(self.get(*tag).parent.take(), Some(*parent));
                    self.get(*parent).children.retain(|child| child != tag);
                }
                MountOp::Delete { tag } => {
                    let mut top = *tag;
                    while let Some(parent) = self.widgets.get(&top).and_then(|w| w.parent) {
                        top = parent;
                    }
                    assert_ne!(top, ROOT, "{tag} deleted while visible");
                    self.widgets.remove(tag).expect("deleted twice");
                }
                MountOp::SetFrame { tag, frame } => self.get(*tag).frame = Some(*frame),
            }
        }
    }

    fn get(&mut self, tag: Tag) -> &mut Widget {
        self.widgets.get_mut(&tag).unwrap_or_else(|| panic!("no widget {tag}"))
    }

    fn frame(&self, tag: Tag) -> [f32; 4] {
        let frame = self.widgets[&tag].frame.expect("has a frame");
        [frame.x, frame.y, frame.width, frame.height]
    }

    fn text(&self, tag: Tag) -> String {
        let spans = self.widgets[&tag].props.get("spans").unwrap().as_array().unwrap();
        spans.iter().map(|span| span.get("text").unwrap().as_str().unwrap()).collect()
    }
}

/// Fixed-width text: every character is half as wide as the font size.
fn measure(request: TextRequest<'_>) -> (f32, f32) {
    let spans = request.content.get("spans").unwrap().as_array().unwrap();
    let mut width = 0.0;
    let mut line = 0.0f32;
    for span in spans {
        let size = span.get("fontSize").unwrap().as_f64().unwrap() as f32;
        width += span.get("text").unwrap().as_str().unwrap().chars().count() as f32 * size / 2.0;
        line = line.max(size);
    }
    match request.max_width {
        Some(max) if width > max => {
            let lines = if max > 0.0 { (width / max).ceil() } else { 1.0 };
            (max.max(line / 2.0), lines * line)
        }
        _ => (width, line),
    }
}

struct Fixture {
    tree: Tree,
    host: Host,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture { tree: Tree::new(100.0, 200.0, 1.0), host: Host::new() }
    }

    fn commit(&mut self, commands: Vec<Command>) -> Commit {
        let commit = self.tree.commit(commands, &mut measure).unwrap();
        self.host.apply(&commit.ops);
        commit
    }
}

fn props<const N: usize>(style: [(&str, Value); N]) -> Value {
    Value::object([("style", Value::object(style))])
}

fn view<const N: usize>(tag: Tag, style: [(&str, Value); N]) -> Command {
    Command::Create { tag, component: "View".into(), props: props(style) }
}

fn text(tag: Tag) -> Command {
    Command::Create { tag, component: "Text".into(), props: props([]) }
}

fn raw(tag: Tag, text: &str) -> Command {
    Command::CreateText { tag, text: text.into() }
}

fn append(parent: Tag, child: Tag) -> Command {
    Command::Append { parent, child }
}

fn before(parent: Tag, child: Tag, before: Tag) -> Command {
    Command::InsertBefore { parent, child, before }
}

#[test]
fn children_stack_vertically_and_stretch() {
    let mut f = Fixture::new();
    f.commit(vec![
        view(1, [("height", 30.into())]),
        view(2, [("flex", 1.into())]),
        append(ROOT, 1),
        append(ROOT, 2),
    ]);
    assert_eq!(f.host.frame(1), [0.0, 0.0, 100.0, 30.0]);
    assert_eq!(f.host.frame(2), [0.0, 30.0, 100.0, 170.0]);
}

#[test]
fn only_changes_reach_the_host() {
    let mut f = Fixture::new();
    f.commit(vec![
        view(1, [("height", 10.into())]),
        view(2, [("height", 10.into())]),
        append(ROOT, 1),
        append(ROOT, 2),
    ]);
    assert_eq!(f.commit(vec![]).ops, []);
    let ops = f.commit(vec![Command::Update { tag: 2, props: props([("height", 20.into())]) }]).ops;
    assert!(
        ops.iter().all(|op| matches!(
            op,
            MountOp::Update { tag: 2, .. } | MountOp::SetFrame { tag: 2, .. }
        ))
    );
}

#[test]
fn text_updates_change_content_and_size() {
    let mut f = Fixture::new();
    f.commit(vec![
        view(1, [("alignItems", "flex-start".into())]),
        text(2),
        raw(3, "Count: "),
        raw(4, "9"),
        append(2, 3),
        append(2, 4),
        append(1, 2),
        append(ROOT, 1),
    ]);
    assert_eq!(f.host.text(2), "Count: 9");
    assert_eq!(f.host.frame(2), [0.0, 0.0, 56.0, 14.0]);
    // Adjacent text with one style is one span.
    assert_eq!(f.host.widgets[&2].props.get("spans").unwrap().as_array().unwrap().len(), 1);

    f.commit(vec![Command::UpdateText { tag: 4, text: "10".into() }]);
    assert_eq!(f.host.text(2), "Count: 10");
    assert_eq!(f.host.frame(2), [0.0, 0.0, 63.0, 14.0]);
}

#[test]
fn nested_text_inherits_and_has_no_widget() {
    let mut f = Fixture::new();
    let outer = Command::Create {
        tag: 1,
        component: "Text".into(),
        props: props([("color", "red".into()), ("fontSize", 20.into())]),
    };
    let inner = Command::Create {
        tag: 2,
        component: "Text".into(),
        props: props([("fontWeight", "bold".into())]),
    };
    f.commit(vec![
        outer,
        inner,
        raw(3, "a"),
        raw(4, "b"),
        append(2, 4),
        append(1, 3),
        append(1, 2),
        append(ROOT, 1),
    ]);
    assert_eq!(f.host.widgets.len(), 2);
    let spans = f.host.widgets[&1].props.get("spans").unwrap().as_array().unwrap();
    assert_eq!(spans[1].get("text"), Some(&"b".into()));
    assert_eq!(spans[1].get("color"), Some(&0xffff_0000u32.into()));
    assert_eq!(spans[1].get("fontWeight"), Some(&700.into()));
    assert_eq!(spans[0].get("fontWeight"), None);

    f.commit(vec![Command::UpdateText { tag: 4, text: "B".into() }]);
    assert_eq!(f.host.text(1), "aB");
}

#[test]
fn text_wraps_at_its_container() {
    let mut f = Fixture::new();
    f.commit(vec![text(1), raw(2, "twenty characters ok"), append(1, 2), append(ROOT, 1)]);
    // 20 characters at 7 wide need 140, in a 100 wide surface.
    assert_eq!(f.host.frame(1), [0.0, 0.0, 100.0, 28.0]);
}

#[test]
fn frames_land_on_physical_pixels() {
    let mut f = Fixture { tree: Tree::new(100.0, 100.0, 3.0), host: Host::new() };
    let mut commands = vec![view(9, [("flexDirection", "row".into()), ("height", 10.into())])];
    for tag in 1..=7 {
        commands.extend([view(tag, [("flex", 1.into())]), append(9, tag)]);
    }
    commands.push(append(ROOT, 9));
    f.commit(commands);
    let mut edge = 0.0;
    for tag in 1..=7 {
        let [x, _, width, _] = f.host.frame(tag);
        assert!((x - edge).abs() < 1e-4, "gap before {tag}");
        let pixels = width * 3.0;
        assert!((pixels - pixels.round()).abs() < 1e-3, "{pixels} is not whole");
        edge = x + width;
    }
    assert!((edge - 100.0).abs() < 1e-4);
}

#[test]
fn removing_a_subtree_removes_one_widget_and_deletes_all() {
    let mut f = Fixture::new();
    f.commit(vec![
        view(1, []),
        view(2, []),
        view(3, []),
        append(2, 3),
        append(1, 2),
        append(ROOT, 1),
    ]);
    let ops = f.commit(vec![Command::Remove { parent: ROOT, child: 1 }]).ops;
    let removes = ops.iter().filter(|op| matches!(op, MountOp::Remove { .. })).count();
    let deletes = ops.iter().filter(|op| matches!(op, MountOp::Delete { .. })).count();
    assert_eq!((removes, deletes), (1, 3));
    assert_eq!(f.host.widgets.len(), 1);
}

#[test]
fn z_index_changes_stacking_but_not_layout() {
    let mut f = Fixture::new();
    f.commit(vec![
        view(1, [("height", 10.into()), ("zIndex", 1.into())]),
        view(2, [("height", 10.into())]),
        append(ROOT, 1),
        append(ROOT, 2),
    ]);
    assert_eq!(f.host.widgets[&ROOT].children, [2, 1]);
    assert_eq!(f.host.frame(1)[1], 0.0);
}

#[test]
fn suspended_content_is_hidden_and_comes_back() {
    let mut f = Fixture::new();
    f.commit(vec![view(1, [("height", 10.into())]), append(ROOT, 1)]);
    f.commit(vec![Command::SetHidden { tag: 1, hidden: true }]);
    assert_eq!(f.host.widgets[&1].props.get("hidden"), Some(&true.into()));
    assert_eq!(f.host.frame(1)[3], 0.0);
    f.commit(vec![Command::SetHidden { tag: 1, hidden: false }]);
    assert_eq!(f.host.widgets[&1].props.get("hidden"), None);
    assert_eq!(f.host.frame(1)[3], 10.0);
}

#[test]
fn resizing_lays_out_again() {
    let mut f = Fixture::new();
    f.commit(vec![view(1, [("width", "50%".into())]), append(ROOT, 1)]);
    f.tree.resize(300.0, 100.0, 1.0);
    f.commit(vec![]);
    assert_eq!(f.host.frame(1)[2], 150.0);
}

#[test]
fn mistakes_are_errors_and_poison_the_tree() {
    let cases: Vec<(Vec<Command>, CommitError)> = vec![
        (vec![append(ROOT, 9)], CommitError::UnknownNode(9)),
        (vec![view(1, []), view(1, [])], CommitError::DuplicateNode(1)),
        (vec![view(ROOT, [])], CommitError::DuplicateNode(ROOT)),
        (vec![view(1, []), view(2, []), append(1, 2), append(2, 1)], CommitError::Cycle(1)),
        (vec![view(1, []), append(1, 1)], CommitError::Cycle(1)),
        (vec![raw(1, "hi"), append(ROOT, 1)], CommitError::TextOutsideText("hi".into())),
        (
            vec![view(1, []), view(2, []), before(1, 2, 7)],
            CommitError::NotAChild { parent: 1, child: 7 },
        ),
        (
            vec![view(1, []), Command::Remove { parent: ROOT, child: 1 }],
            CommitError::NotAChild { parent: ROOT, child: 1 },
        ),
        (vec![text(1), view(2, []), append(1, 2)], CommitError::ViewInsideText),
        (vec![raw(1, "a"), raw(2, "b"), append(1, 2)], CommitError::ChildOfRawText(1)),
        (
            vec![Command::Create { tag: 1, component: "Blink".into(), props: Value::Null }],
            CommitError::UnknownComponent("Blink".into()),
        ),
    ];
    for (commands, expected) in cases {
        let mut tree = Tree::new(100.0, 100.0, 1.0);
        assert_eq!(tree.commit(commands, &mut measure), Err(expected));
        assert_eq!(tree.commit(vec![], &mut measure), Err(CommitError::Poisoned));
    }
}

#[test]
fn a_tag_cannot_be_reused_within_the_commit_that_deletes_it() {
    let mut f = Fixture::new();
    f.commit(vec![view(1, []), append(ROOT, 1)]);
    let commands = vec![Command::Remove { parent: ROOT, child: 1 }, view(1, [])];
    assert_eq!(f.tree.commit(commands, &mut measure), Err(CommitError::DuplicateNode(1)));
}

#[test]
fn very_deep_trees_are_refused_and_deep_ones_work() {
    let nested = |depth: Tag| {
        let mut commands = Vec::new();
        for tag in 1..=depth {
            commands.extend([view(tag, []), append(tag - 1, tag)]);
        }
        commands
    };
    let mib: usize = std::env::var("STACK_MIB").map_or(8, |s| s.parse().unwrap());
    std::thread::Builder::new()
        .stack_size(mib << 20)
        .spawn(move || {
            let mut tree = Tree::new(100.0, 100.0, 1.0);
            assert!(tree.commit(nested(256), &mut measure).is_ok());
            let mut tree = Tree::new(100.0, 100.0, 1.0);
            assert_eq!(tree.commit(nested(257), &mut measure), Err(CommitError::TooDeep));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn unsupported_props_are_reported() {
    let mut f = Fixture::new();
    let props = Value::object([("onMagic", true.into()), ("accessible", "yes".into())]);
    let commit = f
        .commit(vec![Command::Create { tag: 1, component: "View".into(), props }, append(ROOT, 1)]);
    assert_eq!(
        commit.warnings,
        ["prop `onMagic` is not supported", "invalid value for prop `accessible`"]
    );
}

// ---- Gestures ----

fn button(tag: Tag, style: Value) -> Command {
    let props = Value::object([("style", style), ("pressable", true.into())]);
    Command::Create { tag, component: "View".into(), props }
}

fn touch(phase: TouchPhase, x: f32, y: f32) -> Touch {
    Touch { id: 7, phase, x, y }
}

fn names(events: &[gesture::UiEvent]) -> Vec<(Tag, &str)> {
    events.iter().map(|event| (event.tag, event.name)).collect()
}

fn button_fixture() -> Fixture {
    let mut f = Fixture::new();
    let style = Value::object([("height", 40.into()), ("marginTop", 50.into())]);
    f.commit(vec![
        button(1, style),
        text(2),
        raw(3, "Go"),
        append(2, 3),
        append(1, 2),
        append(ROOT, 1),
    ]);
    f
}

#[test]
fn tapping_text_inside_a_button_presses_the_button() {
    let f = button_fixture();
    let mut press = PressRecognizer::default();
    assert_eq!(
        names(&press.handle(&f.tree, touch(TouchPhase::Begin, 5.0, 55.0))),
        [(1, "pressIn")]
    );
    let events = press.handle(&f.tree, touch(TouchPhase::End, 6.0, 56.0));
    assert_eq!(names(&events), [(1, "pressOut"), (1, "press")]);
    assert_eq!(events[1].payload.get("locationY"), Some(&6.0.into()));
    assert_eq!(events[1].payload.get("pageY"), Some(&56.0.into()));
}

#[test]
fn sliding_away_cancels_and_sliding_back_resumes() {
    let f = button_fixture();
    let mut press = PressRecognizer::default();
    press.handle(&f.tree, touch(TouchPhase::Begin, 5.0, 60.0));
    assert_eq!(names(&press.handle(&f.tree, touch(TouchPhase::Move, 5.0, 105.0))), []);
    assert_eq!(
        names(&press.handle(&f.tree, touch(TouchPhase::Move, 5.0, 150.0))),
        [(1, "pressOut")]
    );
    assert_eq!(names(&press.handle(&f.tree, touch(TouchPhase::Move, 5.0, 60.0))), [(1, "pressIn")]);
    press.handle(&f.tree, touch(TouchPhase::Move, 5.0, 150.0));
    assert_eq!(names(&press.handle(&f.tree, touch(TouchPhase::End, 5.0, 150.0))), []);
}

#[test]
fn touches_outside_and_extra_fingers_do_nothing() {
    let f = button_fixture();
    let mut press = PressRecognizer::default();
    assert_eq!(press.handle(&f.tree, touch(TouchPhase::Begin, 5.0, 10.0)), []);
    assert_eq!(press.handle(&f.tree, touch(TouchPhase::End, 5.0, 60.0)), []);
    press.handle(&f.tree, touch(TouchPhase::Begin, 5.0, 60.0));
    let second = Touch { id: 8, phase: TouchPhase::Begin, x: 5.0, y: 60.0 };
    assert_eq!(press.handle(&f.tree, second), []);
    assert_eq!(press.handle(&f.tree, Touch { phase: TouchPhase::End, ..second }), []);
}

#[test]
fn a_button_removed_while_pressed_gets_no_press() {
    let mut f = button_fixture();
    let mut press = PressRecognizer::default();
    press.handle(&f.tree, touch(TouchPhase::Begin, 5.0, 60.0));
    f.commit(vec![Command::Remove { parent: ROOT, child: 1 }]);
    assert_eq!(press.handle(&f.tree, touch(TouchPhase::End, 5.0, 60.0)), []);
    assert_eq!(gesture::activate(&f.tree, 1), None);
}

#[test]
fn the_topmost_element_wins_and_pointer_events_are_respected() {
    let cover = Value::object([("position", "absolute".into()), ("inset", 0.into())]);
    let mut f = button_fixture();
    f.commit(vec![button(10, cover.clone()), append(ROOT, 10)]);
    assert_eq!(f.tree.pressable_at(5.0, 60.0), Some(10));
    let props = Value::object([
        ("style", cover),
        ("pressable", true.into()),
        ("pointerEvents", "none".into()),
    ]);
    f.commit(vec![Command::Update { tag: 10, props }]);
    assert_eq!(f.tree.pressable_at(5.0, 60.0), Some(1));
}

// ---- Any sequence of edits ----

#[derive(Clone, Debug)]
enum Edit {
    Add { parent: usize, before: Option<usize>, height: u8, z: i8 },
    Move { node: usize, parent: usize, before: Option<usize> },
    Restyle { node: usize, height: u8, z: i8 },
    Remove { node: usize },
    Commit,
}

fn any_edit() -> impl Strategy<Value = Edit> {
    let index = || any::<usize>();
    prop_oneof![
        4 => (index(), any::<Option<usize>>(), any::<u8>(), -1..2i8)
            .prop_map(|(parent, before, height, z)| Edit::Add { parent, before, height, z }),
        3 => (index(), index(), any::<Option<usize>>())
            .prop_map(|(node, parent, before)| Edit::Move { node, parent, before }),
        2 => (index(), any::<u8>(), -1..2i8).prop_map(|(node, height, z)| Edit::Restyle { node, height, z }),
        2 => index().prop_map(|node| Edit::Remove { node }),
        2 => Just(Edit::Commit),
    ]
}

/// The simplest possible tree, to compare against.
#[derive(Default)]
struct Model {
    children: BTreeMap<Tag, Vec<Tag>>,
    z: BTreeMap<Tag, i8>,
    height: BTreeMap<Tag, u8>,
}

impl Model {
    fn pick(&self, index: usize) -> Tag {
        *self.children.keys().nth(index % self.children.len()).unwrap()
    }
    fn parent(&self, tag: Tag) -> Option<Tag> {
        self.children.iter().find(|(_, c)| c.contains(&tag)).map(|(parent, _)| *parent)
    }
    fn is_inside(&self, tag: Tag, ancestor: Tag) -> bool {
        tag == ancestor || self.parent(tag).is_some_and(|parent| self.is_inside(parent, ancestor))
    }
    fn place(&mut self, parent: Tag, child: Tag, before_index: Option<usize>) -> Command {
        for children in self.children.values_mut() {
            children.retain(|tag| *tag != child);
        }
        let siblings = self.children.get_mut(&parent).unwrap();
        match before_index.filter(|_| !siblings.is_empty()) {
            Some(index) => {
                let index = index % siblings.len();
                let sibling = siblings[index];
                siblings.insert(index, child);
                before(parent, child, sibling)
            }
            None => {
                siblings.push(child);
                append(parent, child)
            }
        }
    }
    fn remove(&mut self, tag: Tag) {
        for child in self.children.remove(&tag).unwrap_or_default() {
            self.remove(child);
        }
    }
    fn check(&self, host: &Host) {
        assert!(host.widgets.keys().eq(self.children.keys()));
        for (tag, children) in &self.children {
            let mut wanted = children.clone();
            wanted.sort_by_key(|child| self.z[child]);
            assert_eq!(host.widgets[tag].children, wanted, "children of {tag}");
            if let Some(height) = self.height.get(tag) {
                assert_eq!(host.frame(*tag)[3], f32::from(*height), "height of {tag}");
            }
        }
    }
}

proptest! {
    /// Whatever React does, the host ends up showing exactly that.
    #[test]
    fn the_host_always_matches_the_tree(edits in prop::collection::vec(any_edit(), 1..80)) {
        let mut f = Fixture::new();
        let mut model = Model::default();
        model.children.insert(ROOT, vec![]);
        let mut next_tag = 1;
        let mut pending = Vec::new();
        let style = |height: u8, z: i8| [("height", Value::from(height)), ("zIndex", z.into())];
        for edit in edits.into_iter().chain([Edit::Commit]) {
            match edit {
                Edit::Add { parent, before, height, z } => {
                    let parent = model.pick(parent);
                    let tag = next_tag;
                    next_tag += 1;
                    pending.push(view(tag, style(height, z)));
                    model.children.insert(tag, vec![]);
                    model.z.insert(tag, z);
                    model.height.insert(tag, height);
                    pending.push(model.place(parent, tag, before));
                }
                Edit::Move { node, parent, before } => {
                    let (node, parent) = (model.pick(node), model.pick(parent));
                    if node != ROOT && !model.is_inside(parent, node) {
                        pending.push(model.place(parent, node, before));
                    }
                }
                Edit::Restyle { node, height, z } => {
                    let node = model.pick(node);
                    if node != ROOT {
                        pending.push(Command::Update { tag: node, props: props(style(height, z)) });
                        model.z.insert(node, z);
                        model.height.insert(node, height);
                    }
                }
                Edit::Remove { node } => {
                    let node = model.pick(node);
                    if let Some(parent) = model.parent(node) {
                        pending.push(Command::Remove { parent, child: node });
                        model.children.get_mut(&parent).unwrap().retain(|tag| *tag != node);
                        model.remove(node);
                    }
                }
                Edit::Commit => {
                    f.commit(std::mem::take(&mut pending));
                    model.check(&f.host);
                }
            }
        }
    }

    /// Input from JavaScript is never trusted.
    #[test]
    fn nonsense_commands_never_panic(
        commands in prop::collection::vec(
            prop::collection::vec(prop_oneof![
                (0..9u32).prop_map(Value::from),
                Just(Value::from("View")),
                Just(Value::from("Text")),
                Just(Value::from(true)),
                Just(props([("flex", 1.into())])),
            ], 0..5),
            0..40,
        )
    ) {
        let mut tree = Tree::new(100.0, 100.0, 2.0);
        for items in commands {
            if let Ok(command) = Command::from_value(&Value::Array(items)) {
                if tree.commit([command], &mut measure).is_err() {
                    break;
                }
            }
        }
    }
}
