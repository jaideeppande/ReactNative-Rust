// Drives the renderer with a stand-in for Rust that applies commands as
// strictly as crates/core/src/tree.rs does.

import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import type { ReactNode } from 'react';

interface Node {
  tag: number;
  component?: string;
  props?: any;
  text?: string;
  hidden?: boolean;
  parent?: Node;
  children: Node[];
}

let nodes: Map<number, Node>;
let commits: any[][];
let logs: [number, string][];
let errors: string[];

beforeEach(() => {
  nodes = new Map([[0, { tag: 0, children: [] }]]);
  commits = [];
  logs = [];
  errors = [];
});

const find = (tag: number): Node => {
  const node = nodes.get(tag);
  assert(node, `node ${tag} does not exist`);
  return node;
};

function place(parent: Node, child: Node, before?: Node) {
  if (child.parent) child.parent.children.splice(child.parent.children.indexOf(child), 1);
  const index = before ? parent.children.indexOf(before) : parent.children.length;
  assert(index >= 0, 'the sibling is not in the parent');
  parent.children.splice(index, 0, child);
  child.parent = parent;
}

function destroy(node: Node) {
  nodes.delete(node.tag);
  node.children.forEach(destroy);
}

// Our setup replaces these globals, so keep the originals.
const nodeTimers = { setTimeout, clearTimeout, setInterval, clearInterval };
const clock = performance;
const timers = new Map<number, NodeJS.Timeout>();

Object.assign(globalThis, {
  __ferrous_commit(_surface: number, commands: any[][]) {
    commits.push(commands);
    for (const [op, a, b, c] of commands) {
      switch (op) {
        case 0:
        case 1:
          assert(!nodes.has(a), `node ${a} was created twice`);
          nodes.set(
            a,
            op === 0 ? { tag: a, component: b, props: c, children: [] } : { tag: a, text: b, children: [] },
          );
          break;
        case 2: place(find(a), find(b)); break;
        case 3: place(find(a), find(b), find(c)); break;
        case 4: {
          const [parent, child] = [find(a), find(b)];
          assert.equal(child.parent, parent);
          parent.children.splice(parent.children.indexOf(child), 1);
          destroy(child);
          break;
        }
        case 5: find(a).props = b; break;
        case 6: find(a).text = b; break;
        case 7: find(a).hidden = b; break;
        default: assert.fail(`unknown command ${op}`);
      }
    }
  },
  __ferrous_log: (level: number, message: string) => void logs.push([level, message]),
  __ferrous_reportError: (message: string) => void errors.push(message),
  __ferrous_now: () => clock.now(),
  __ferrous_setTimer(id: number, delay: number, repeats: boolean) {
    const start = repeats ? nodeTimers.setInterval : nodeTimers.setTimeout;
    timers.set(id, start(() => (globalThis as any).__ferrous_receive('timer', id), delay));
  },
  __ferrous_clearTimer: (id: number) => nodeTimers.clearTimeout(timers.get(id)),
  __ferrous_modules: () => [
    { name: 'Math', methods: [{ name: 'add', background: false }, { name: 'slow', background: true }] },
  ],
  __ferrous_callModule: (module: string, method: string, args: any[]) =>
    `${module}.${method}(${args})`,
  __ferrous_callModuleInBackground(call: number, _module: string, _method: string, args: any[]) {
    nodeTimers.setTimeout(() =>
      (globalThis as any).__ferrous_receive('moduleResult', call, args[0] !== 'bad', args[0]),
    );
  },
});

const { AppRegistry, NativeModules, Pressable, StyleSheet, Text, View } = await import(
  '../dist/index.js'
);
const React = await import('react');
const h = React.createElement;

const settle = () => new Promise((resolve) => nodeTimers.setTimeout(resolve, 30));
const send = (...args: any[]) => (globalThis as any).__ferrous_receive(...args);

let nextSurface = 1;
async function show(element: ReactNode) {
  const surface = nextSurface++;
  let update!: (element: ReactNode) => void;
  AppRegistry.registerComponent('Test', () => () => {
    const [current, setCurrent] = React.useState(element);
    update = setCurrent;
    return current;
  });
  send('start', surface, 'Test', {});
  await settle();
  return {
    surface,
    async update(next: ReactNode) {
      commits = [];
      update(next);
      await settle();
    },
  };
}

/** The tree as compact text. */
function draw(node = find(0)): string {
  const inside = node.children.map((child) => draw(child)).join(' ');
  if (node.text !== undefined) return JSON.stringify(node.text);
  if (node.tag === 0) return inside;
  const name = `${node.hidden ? 'hidden ' : ''}${node.props.testID ?? node.component}`;
  return inside ? `${name}(${inside})` : name;
}

const box = (id: string, ...children: ReactNode[]) => h(View, { key: id, testID: id }, ...children);

test('the first render is one commit', async () => {
  await show(box('a', box('b', h(Text, null, 'hi ', 5)), box('c')));
  assert.equal(draw(), 'a(b(Text("hi " "5")) c)');
  assert.equal(commits.length, 1);
  assert.deepEqual(errors, []);
  assert.deepEqual(logs, []);
});

test('keyed lists survive any reordering', async () => {
  const list = (ids: string) => box('list', ...[...ids].map((id) => box(id)));
  const app = await show(list('abcde'));
  const tags = new Map(find(find(0).children[0]!.tag).children.map((n) => [n.props.testID, n.tag]));
  for (const ids of ['edcba', 'aebdc', 'cxa', '', 'abc', 'zabyc']) {
    await app.update(list(ids));
    assert.equal(draw(), ids ? `list(${[...ids].join(' ')})` : 'list');
  }
  await app.update(list('abcde'));
  assert(tags.size === 5);
});

test('nothing is sent when nothing native changed', async () => {
  const screen = (padding: number) =>
    h(Pressable, { style: [{ padding }, null], onPress: () => padding });
  const app = await show(screen(1));
  await app.update(screen(1));
  assert.deepEqual(commits, []);
  await app.update(screen(2));
  assert.equal(commits.length, 1);
  assert.equal(commits[0]!.length, 1);
});

test('events reach the latest handler', async () => {
  const pressed: string[] = [];
  const button = (name: string) => h(Pressable, { testID: 'b', onPress: () => pressed.push(name) });
  const app = await show(button('old'));
  const { tag } = find(0).children[0]!;
  await app.update(button('new'));
  send('event', tag, 'press', {});
  send('event', 9999, 'press', {});
  assert.deepEqual(pressed, ['new']);
});

test('a disabled Pressable stops looking pressed', async () => {
  const button = (disabled: boolean) =>
    h(Pressable, { disabled, style: ({ pressed }) => ({ opacity: pressed ? 0.5 : 1 }) });
  const app = await show(button(false));
  const node = find(0).children[0]!;
  send('event', node.tag, 'pressIn', {});
  await settle();
  assert.equal(node.props.style.opacity, 0.5);
  await app.update(button(true));
  assert.deepEqual(
    [node.props.style.opacity, node.props.pressable, node.props.disabled],
    [1, false, true],
  );
  await app.update(button(false));
  assert.equal(node.props.style.opacity, 1);
});

test('Suspense hides content and brings it back', async () => {
  let resolve!: () => void;
  const wait = new Promise<void>((r) => (resolve = r));
  const Waiting = () => (React.use(wait), box('ready'));
  const tree = (inner: ReactNode) =>
    h(React.Suspense, { fallback: box('spinner') }, box('kept'), inner);
  const app = await show(tree(null));
  assert.equal(draw(), 'kept');
  await app.update(tree(h(Waiting)));
  assert.equal(draw(), 'hidden kept spinner');
  resolve();
  // React shows a fallback for at least 300 ms, so that it does not flicker.
  for (let i = 0; i < 50 && draw() !== 'kept ready'; i++) await settle();
  assert.equal(draw(), 'kept ready');
});

test('text outside Text is a clear error', async () => {
  await show(h(View, null, 'oops'));
  assert.match(errors[0]!, /"oops"/);
  assert.match(errors[0]!, /within a <Text>/);
  assert.equal(draw(), '');
});

test('error boundaries work', async () => {
  class Boundary extends React.Component<{ children: ReactNode }> {
    override state = { failed: false };
    static getDerivedStateFromError = () => ({ failed: true });
    override render() {
      return this.state.failed ? box('sorry') : this.props.children;
    }
  }
  const Broken = () => {
    throw new Error('broken');
  };
  await show(h(Boundary, null, h(Broken)));
  assert.equal(draw(), 'sorry');
  assert.deepEqual(errors, []);
  assert(logs.some(([level, message]) => level === 3 && message.includes('broken')));
});

test('stopping a surface runs clean-up and removes everything', async () => {
  const events: string[] = [];
  const Effects = () => {
    React.useLayoutEffect(() => () => void events.push('layout'), []);
    React.useEffect(() => () => void events.push('passive'), []);
    return box('x');
  };
  const { surface } = await show(h(Effects));
  send('stop', surface);
  assert.deepEqual(events, ['layout', 'passive']);
  assert.equal(nodes.size, 1);
});

test('refs give the native tag', async () => {
  const ref = React.createRef<any>();
  await show(h(View, { ref }));
  assert.equal(ref.current.nativeTag, find(0).children[0]!.tag);
});

test('native modules return values and promises', async () => {
  const modules = NativeModules as any;
  assert.equal(modules.Math.add(1, 2), 'Math.add(1,2)');
  assert.equal(await modules.Math.slow('good'), 'good');
  await assert.rejects(modules.Math.slow('bad'), /bad/);
});

test('timers and microtasks', async () => {
  const seen: unknown[] = [];
  const g = globalThis as any;
  g.setTimeout((a: number) => seen.push(a), 1, 'timeout');
  g.clearTimeout(g.setTimeout(() => seen.push('never'), 1));
  let ticks = 0;
  const interval = g.setInterval(() => ++ticks === 2 && g.clearInterval(interval), 1);
  g.queueMicrotask(() => seen.push('micro'));
  g.queueMicrotask(() => {
    throw new Error('from microtask');
  });
  await settle();
  assert.deepEqual(seen, ['micro', 'timeout']);
  assert.equal(ticks, 2);
  assert.match(errors[0]!, /from microtask/);
  assert.throws(() => g.setTimeout('code'), TypeError);
});

test('console formats like other platforms', () => {
  const loop: any = { a: 1 };
  loop.self = loop;
  console.log('%s has %d', 'x', 2, { list: [1, 'b', null] }, loop, undefined);
  console.warn('100%', new Map().size);
  assert.deepEqual(logs, [
    [1, 'x has 2 { list: [1, "b", null] } { a: 1, self: [Circular] } undefined'],
    [2, '100% 0'],
  ]);
});

test('StyleSheet.flatten lets later styles win', () => {
  assert.deepEqual(
    StyleSheet.flatten([{ flex: 1, top: 1 }, [null, false, { top: 2 }], undefined]),
    { flex: 1, top: 2 },
  );
});
