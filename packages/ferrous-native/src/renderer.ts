// Connects React to the Rust core.
//
// React changes the tree only while it commits, never while it renders. So
// each commit collects its changes in a list and sends them in one call.

import type { ReactNode } from 'react';
import { createContext } from 'react';
import Reconciler from 'react-reconciler';
import {
  ConcurrentRoot,
  DefaultEventPriority,
  DiscreteEventPriority,
  NoEventPriority,
} from 'react-reconciler/constants.js';

import { type Command, type Data, inspect, onReceive, reportError } from './bridge.js';
import { StyleSheet } from './StyleSheet.js';

type Props = Record<string, unknown>;

/** What a `ref` to a component gives you. */
export interface NativeElement {
  /** Identifies the widget in native code. */
  readonly nativeTag: number;
}

interface Container {
  tag: 0;
  surface: number;
  commands: Command[];
}

interface Instance {
  kind: 'instance';
  tag: number;
  container: Container;
  component: string;
  props: Props;
  /** Children in order. After mounting, only used to forget them again. */
  children: Child[];
  mounted: boolean;
  element: NativeElement;
}

interface TextInstance {
  kind: 'text';
  tag: number;
  container: Container;
  text: string;
  mounted: boolean;
}

type Child = Instance | TextInstance;

/** Mounted instances, for finding the target of an event. */
const instances = new Map<number, Instance>();
// 0 is the root of every surface.
let nextTag = 1;
let updatePriority: number = NoEventPriority;
let eventPriority: number = DefaultEventPriority;

function nativeProps(props: Props): { [key: string]: Data } {
  const result: { [key: string]: Data } = {};
  for (const key in props) {
    const value = props[key];
    if (key === 'style') {
      result.style = StyleSheet.flatten(value as any) as Data;
    } else if (key !== 'children' && typeof value !== 'function' && value !== undefined) {
      result[key] = value as Data;
    }
  }
  return result;
}

function sameData(a: Data, b: Data): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const keys = Object.keys(a);
  return (
    keys.length === Object.keys(b).length &&
    keys.every((key) => key in b && sameData((a as any)[key], (b as any)[key]))
  );
}

/** Creates a node in Rust, unless it is there already. */
function mount(child: Child): void {
  if (child.mounted) return;
  child.mounted = true;
  const { commands } = child.container;
  if (child.kind === 'text') {
    commands.push([1, child.tag, child.text]);
    return;
  }
  instances.set(child.tag, child);
  commands.push([0, child.tag, child.component, nativeProps(child.props)]);
  for (const grandchild of child.children) {
    mount(grandchild);
    commands.push([2, child.tag, grandchild.tag]);
  }
}

function forget(child: Child): void {
  if (child.kind === 'text') return;
  instances.delete(child.tag);
  child.children.forEach(forget);
}

function detach(siblings: Child[], child: Child): void {
  const index = siblings.indexOf(child);
  if (index >= 0) siblings.splice(index, 1);
}

function append(parent: Instance | Container, child: Child): void {
  if ('children' in parent) {
    detach(parent.children, child);
    parent.children.push(child);
  }
  mount(child);
  child.container.commands.push([2, parent.tag, child.tag]);
}

function insertBefore(parent: Instance | Container, child: Child, before: Child): void {
  if ('children' in parent) {
    detach(parent.children, child);
    parent.children.splice(parent.children.indexOf(before), 0, child);
  }
  mount(child);
  child.container.commands.push([3, parent.tag, child.tag, before.tag]);
}

function remove(parent: Instance | Container, child: Child): void {
  if ('children' in parent) detach(parent.children, child);
  forget(child);
  child.container.commands.push([4, parent.tag, child.tag]);
}

const setHidden = (child: Child, hidden: boolean) =>
  void child.container.commands.push([7, child.tag, hidden]);

const nothing = () => {};

interface HostContext {
  insideText: boolean;
}
const outsideText: HostContext = { insideText: false };
const insideText: HostContext = { insideText: true };

// The published types lag behind React, so this object is not checked against
// them. The tests exercise every method that React calls.
const hostConfig: any = {
  rendererPackageName: 'ferrous-native',
  rendererVersion: '0.1.0',
  isPrimaryRenderer: true,
  warnsIfNotActing: false,
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,

  getRootHostContext: () => outsideText,
  getChildHostContext: (_: HostContext, component: string) =>
    component === 'Text' ? insideText : outsideText,
  getPublicInstance: (instance: Instance) => instance.element,
  shouldSetTextContent: () => false,

  createInstance(component: string, props: Props, container: Container): Instance {
    const tag = nextTag++;
    return {
      kind: 'instance',
      tag,
      container,
      component,
      props,
      children: [],
      mounted: false,
      element: Object.freeze({ nativeTag: tag }),
    };
  },
  createTextInstance(text: string, container: Container, context: HostContext): TextInstance {
    if (!context.insideText) {
      throw new Error(`Text strings must be rendered within a <Text> component: ${inspect(text, 1)}`);
    }
    return { kind: 'text', tag: nextTag++, container, text, mounted: false };
  },
  // Runs while rendering, when the parent is not mounted yet.
  appendInitialChild: (parent: Instance, child: Child) => void parent.children.push(child),
  finalizeInitialChildren: () => false,

  prepareForCommit: () => null,
  resetAfterCommit(container: Container) {
    const commands = container.commands;
    if (commands.length === 0) return;
    container.commands = [];
    __ferrous_commit(container.surface, commands);
  },
  clearContainer: nothing,
  appendChild: append,
  appendChildToContainer: append,
  insertBefore,
  insertInContainerBefore: insertBefore,
  removeChild: remove,
  removeChildFromContainer: remove,
  commitUpdate(instance: Instance, _component: string, oldProps: Props, newProps: Props) {
    // Event handlers are looked up here, so they always need the new props.
    instance.props = newProps;
    const next = nativeProps(newProps);
    if (!sameData(nativeProps(oldProps), next)) {
      instance.container.commands.push([5, instance.tag, next]);
    }
  },
  commitTextUpdate(instance: TextInstance, _oldText: string, newText: string) {
    instance.text = newText;
    instance.container.commands.push([6, instance.tag, newText]);
  },
  hideInstance: (instance: Instance) => setHidden(instance, true),
  unhideInstance: (instance: Instance) => setHidden(instance, false),
  hideTextInstance: (instance: TextInstance) => setHidden(instance, true),
  unhideTextInstance: (instance: TextInstance) => setHidden(instance, false),
  resetTextContent: nothing,
  detachDeletedInstance: nothing,
  preparePortalMount: nothing,

  setCurrentUpdatePriority: (priority: number) => void (updatePriority = priority),
  getCurrentUpdatePriority: () => updatePriority,
  resolveUpdatePriority: () => updatePriority || eventPriority,
  resolveEventType: () => null,
  resolveEventTimeStamp: () => -1.1,
  trackSchedulerEvent: nothing,
  shouldAttemptEagerTransition: () => false,
  requestPostPaintCallback: nothing,

  scheduleTimeout: (...args: [any, any]) => (globalThis as any).setTimeout(...args),
  cancelTimeout: (id: unknown) => (globalThis as any).clearTimeout(id),
  noTimeout: -1,
  supportsMicrotasks: true,
  scheduleMicrotask: (fn: () => void) => (globalThis as any).queueMicrotask(fn),

  maySuspendCommit: () => false,
  maySuspendCommitOnUpdate: () => false,
  maySuspendCommitInSyncRender: () => false,
  preloadInstance: () => true,
  startSuspendingCommit: () => null,
  suspendInstance: nothing,
  suspendOnActiveViewTransition: nothing,
  waitForCommitToBeReady: () => null,
  getSuspendedCommitReason: () => null,

  NotPendingTransition: null,
  HostTransitionContext: createContext(null),
  resetFormInstance: nothing,
  bindToConsole: (method: 'error', args: unknown[]) => () => (globalThis as any).console[method](...args),

  getInstanceFromNode: () => null,
  beforeActiveInstanceBlur: nothing,
  afterActiveInstanceBlur: nothing,
  prepareScopeUpdate: nothing,
  getInstanceFromScope: () => null,
};

const reconciler: any = Reconciler(hostConfig);
const roots = new Map<number, unknown>();

function withStack(error: unknown, componentStack: string | null | undefined): unknown {
  if (!(error instanceof Error) || !componentStack) return error;
  const copy = new Error(error.message);
  copy.name = error.name;
  copy.stack = `${error.stack ?? error}\n\nIn component:${componentStack}`;
  return copy;
}

/** Renders into a surface, replacing what it shows. */
export function render(element: ReactNode, surface: number): void {
  let root = roots.get(surface);
  if (root === undefined) {
    const container: Container = { tag: 0, surface, commands: [] };
    root = reconciler.createContainer(
      container,
      ConcurrentRoot,
      null,
      false,
      null,
      '',
      (error: unknown, info: any) => reportError(withStack(error, info?.componentStack)),
      (error: unknown, info: any) =>
        (globalThis as any).console.error(withStack(error, info?.componentStack)),
      (error: unknown) => (globalThis as any).console.warn(error),
      nothing,
    );
    roots.set(surface, root);
  }
  reconciler.updateContainer(element, root, null, null);
}

/** Unmounts a surface. All effects have been cleaned up when this returns. */
export function unmount(surface: number): void {
  const root = roots.get(surface);
  if (root === undefined) return;
  roots.delete(surface);
  reconciler.updateContainerSync(null, root, null, null);
  reconciler.flushSyncWork();
  reconciler.flushPassiveEffects();
}

const handlers: Record<string, string> = {
  press: 'onPress',
  pressIn: 'onPressIn',
  pressOut: 'onPressOut',
};

onReceive('event', (tag: number, name: string, nativeEvent: Data) => {
  const instance = instances.get(tag);
  const handler = instance?.props[handlers[name] ?? ''];
  // The element may be gone by now, or not care.
  if (typeof handler !== 'function') return;
  const previous = eventPriority;
  // Makes React finish the updates this causes before anything else.
  eventPriority = DiscreteEventPriority;
  try {
    handler({ type: name, nativeEvent, target: instance!.element, timeStamp: __ferrous_now() });
  } finally {
    eventPriority = previous;
  }
});
