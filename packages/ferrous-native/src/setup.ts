// Globals that apps and React expect but Hermes does not have. This must run
// before React does, which the Metro config takes care of.

import { inspect, onReceive, reportError } from './bridge.js';

const target = globalThis as any;

const timers = new Map<number, () => void>();
let nextTimer = 1;

function setTimer(repeats: boolean, callback: unknown, delay: unknown, args: unknown[]): number {
  if (typeof callback !== 'function') throw new TypeError('A timer needs a function to call');
  const id = nextTimer++;
  timers.set(id, () => {
    if (!repeats) timers.delete(id);
    callback(...args);
  });
  __ferrous_setTimer(id, Number(delay ?? 0), repeats);
  return id;
}

function clearTimer(id: unknown): void {
  if (typeof id === 'number' && timers.delete(id)) __ferrous_clearTimer(id);
}

onReceive('timer', (id: number) => timers.get(id)?.());

function define(name: string, value: unknown): void {
  Object.defineProperty(target, name, {
    value,
    configurable: true,
    writable: true,
    enumerable: false,
  });
}

define('setTimeout', (fn: unknown, delay?: unknown, ...args: unknown[]) =>
  setTimer(false, fn, delay, args),
);
define('setInterval', (fn: unknown, delay?: unknown, ...args: unknown[]) =>
  setTimer(true, fn, delay, args),
);
define('setImmediate', (fn: unknown, ...args: unknown[]) => setTimer(false, fn, 0, args));
define('clearTimeout', clearTimer);
define('clearInterval', clearTimer);
define('clearImmediate', clearTimer);
// Not tied to the display yet, so this is only an approximation.
define('requestAnimationFrame', (fn: (time: number) => void) =>
  setTimer(false, () => fn(__ferrous_now()), 1000 / 60, []),
);
define('cancelAnimationFrame', clearTimer);

define('queueMicrotask', (fn: () => void) => {
  if (typeof fn !== 'function') throw new TypeError('queueMicrotask needs a function to call');
  // An error must reach the developer, not reject a promise nobody sees.
  Promise.resolve().then(() => {
    try {
      fn();
    } catch (error) {
      reportError(error);
    }
  });
});

define('performance', { now: __ferrous_now });
define('reportError', reportError);
define('global', target);
define('window', target);

function logger(level: number) {
  return (...args: unknown[]) => {
    // React and others use %s and friends in warnings.
    let [first, ...rest] = args;
    if (typeof first === 'string') {
      first = first.replace(/%([sdifoOc%])/g, (match, kind: string) => {
        if (kind === '%') return '%';
        if (rest.length === 0) return match;
        const value = rest.shift();
        return kind === 'c' ? '' : inspect(value);
      });
    }
    const all = args.length === 0 ? [] : [first, ...rest];
    __ferrous_log(level, all.map((value) => inspect(value)).join(' '));
  };
}
const ignore = () => {};
define('console', {
  debug: logger(0),
  trace: logger(0),
  log: logger(1),
  info: logger(1),
  warn: logger(2),
  error: logger(3),
  group: logger(1),
  groupCollapsed: logger(1),
  groupEnd: ignore,
  time: ignore,
  timeEnd: ignore,
  table: logger(1),
  assert(condition: unknown, ...args: unknown[]) {
    if (!condition) logger(3)('Assertion failed:', ...args);
  },
});

const hermes = target.HermesInternal;
if (hermes?.enablePromiseRejectionTracker) {
  hermes.enablePromiseRejectionTracker({
    allRejections: true,
    // Not fatal, as in React Native.
    onUnhandled: (_id: number, error: unknown) =>
      target.console.error('Unhandled promise rejection:', error),
    onHandled: ignore,
  });
}
