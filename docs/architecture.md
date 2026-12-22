# How it works

```
             JavaScript thread                                │  UI thread
                                                              │
 React ──► renderer.ts ──► Tree ──► layout ──► diff ──► batch ┼─► Kotlin or Swift ──► widgets
   ▲        (commands)    (Rust)   (Taffy)                    │          │
   └──────── events ◄──── press recognizer ◄──────────────────┼───── touches
```

## One update, step by step

1. **React** renders and compares, as always. For every change it calls the
   [renderer](../packages/ferrous-native/src/renderer.ts), which only writes
   down a list of commands such as "create view 7" or "insert 7 into 3".
2. When React is done, the whole list goes to Rust in **one call**.
3. Rust applies it to its [tree](../crates/core/src/tree.rs), computes the
   layout with [Taffy](https://github.com/DioxusLabs/taffy), and compares the
   result with what is on screen.
4. The difference is a **batch** of [mount operations](../crates/core/src/mount.rs):
   create, update, insert, remove, delete, set frame. Views that only group
   things for layout do not become widgets.
5. The host decodes the batch and carries it out on the UI thread, in order. It
   makes no decisions of its own.

Touches go the other way. The host sends positions to Rust, which finds out
what they hit, recognizes presses, and calls the handlers in JavaScript.

## The parts

| Folder | What it does |
| --- | --- |
| [`crates/core`](../crates/core) | Tree, styles, layout, diff, presses. No `unsafe`, no platform, no JavaScript. |
| [`crates/hermes`](../crates/hermes) | A small safe interface to the Hermes engine, through a C++ shim. |
| [`crates/runtime`](../crates/runtime) | The `ferrous-native` crate that apps use: the engine thread, timers, native modules, and the C and Java interfaces. |
| [`crates/macros`](../crates/macros) | `#[native_module]` and `#[derive(JsObject)]`. |
| [`packages/ferrous-native`](../packages/ferrous-native) | The npm package: components, React renderer, globals such as `setTimeout`. |
| [`platform/android`](../platform/android) | The host in Kotlin. |
| [`platform/ios`](../platform/ios) | The host in Swift. |
| [`examples/counter`](../examples/counter) | An app that uses all of it, and most of the tests that do. |

## Threads

- The **JavaScript thread** runs JavaScript and all of the core. The host
  creates it, with 8 MiB of stack because React and layout recurse, and calls
  `run`, which returns only at shutdown. Text is measured here too, by calling
  the host directly.
- The **UI thread** applies batches and forwards touches. It never waits for
  JavaScript.
- **Worker threads** run module methods marked `#[background]`, whose results
  are promises.

Everything that enters the JavaScript thread comes through one queue, so there
are no locks in the core.

## Data

Only one kind of data crosses any border: a `Value`, which is what JSON can
express plus `undefined`. Its [encoding](../crates/core/src/value.rs) is a type
byte followed by little-endian data. There are four implementations (Rust, C++,
Kotlin, Swift), all tested against
[the same examples](../testdata/value-vectors.txt).

The C++ shim converts JavaScript values to bytes and back. Rust never holds a
JavaScript object, so it cannot get garbage collection wrong. No C++ exception
leaves the shim, and no Rust panic enters it.

Sizes and positions are in density-independent units, but Rust rounds them to
physical pixels, so hosts only convert.

## Errors

- A mistake in JavaScript reaches the host's `onError`. By default the app
  crashes, as it would for any other uncaught exception.
- A mistake in our own bridge, such as inserting a view that does not exist, is
  reported the same way, with the name of the operation.
- A panic in a native module rejects the promise or throws in JavaScript.
