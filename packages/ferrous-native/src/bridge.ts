// The functions that crates/runtime/src/engine.rs defines, and the one it calls.

/** Anything that can cross to Rust. Functions and class instances cannot. */
export type Data = undefined | null | boolean | number | string | Data[] | { [key: string]: Data };

/** One change to the tree. Mirrors `Command` in crates/core/src/tree.rs. */
export type Command =
  | [op: 0, tag: number, component: string, props: Data]
  | [op: 1, tag: number, text: string]
  | [op: 2, parent: number, child: number]
  | [op: 3, parent: number, child: number, before: number]
  | [op: 4, parent: number, child: number]
  | [op: 5, tag: number, props: Data]
  | [op: 6, tag: number, text: string]
  | [op: 7, tag: number, hidden: boolean];

export interface ModuleDescription {
  name: string;
  methods: { name: string; background: boolean }[];
}

declare global {
  function __ferrous_commit(surface: number, commands: Command[]): void;
  function __ferrous_log(level: number, message: string): void;
  function __ferrous_reportError(message: string, stack: string): void;
  function __ferrous_now(): number;
  function __ferrous_setTimer(id: number, delay: number, repeats: boolean): void;
  function __ferrous_clearTimer(id: number): void;
  function __ferrous_modules(): ModuleDescription[];
  function __ferrous_callModule(module: string, method: string, args: Data[]): Data;
  function __ferrous_callModuleInBackground(
    call: number,
    module: string,
    method: string,
    args: Data[],
  ): void;
  var __ferrous_receive: (kind: string, ...args: any[]) => void;
}

const receivers = new Map<string, (...args: any[]) => void>();

/** Handles one kind of message from Rust. */
export function onReceive(kind: string, receiver: (...args: any[]) => void): void {
  receivers.set(kind, receiver);
}

globalThis.__ferrous_receive = (kind, ...args) => {
  const receiver = receivers.get(kind);
  if (receiver === undefined) throw new Error(`Nothing handles '${kind}' messages`);
  receiver(...args);
};

export function reportError(error: unknown): void {
  if (error instanceof Error) {
    __ferrous_reportError(String(error), error.stack ?? '');
  } else {
    __ferrous_reportError(`Uncaught ${inspect(error)}`, '');
  }
}

/** A readable form of any value, for logs. */
export function inspect(value: unknown, depth = 0, seen: object[] = []): string {
  if (typeof value === 'string') return depth === 0 ? value : JSON.stringify(value);
  if (typeof value === 'bigint') return `${value}n`;
  if (typeof value === 'function') return `[Function ${value.name || 'anonymous'}]`;
  if (typeof value !== 'object' || value === null) return String(value);
  if (value instanceof Error) return value.stack || String(value);
  if (seen.includes(value)) return '[Circular]';
  if (depth > 3) return Array.isArray(value) ? '[Array]' : '[Object]';
  const next = (inner: unknown) => inspect(inner, depth + 1, [...seen, value]);
  if (Array.isArray(value)) return `[${value.map(next).join(', ')}]`;
  const entries = Object.entries(value).map(([key, inner]) => `${key}: ${next(inner)}`);
  return entries.length === 0 ? '{}' : `{ ${entries.join(', ')} }`;
}
