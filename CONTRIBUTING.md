# Contributing

Thank you for helping. Small pull requests with a test are the easiest to
review. For anything larger, please open an issue first, so that nobody works
for nothing. The [roadmap](docs/roadmap.md) shows what we need most.

## Setting up

Follow "Try it" in the [README](README.md), and read
[how it works](docs/architecture.md). You can work on almost everything on
Linux, Windows with WSL, or macOS, without a phone.

## Checking your change

| What you changed | Run |
| --- | --- |
| Rust | `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` |
| JavaScript | `npm test`, then `npm run bundle` and `cargo test -p counter` |
| A native module of the example | `UPDATE_TYPES=1 cargo test -p counter --test types` |
| Kotlin | `./gradlew test` in `examples/counter/android`, with Java 21. Runs the whole app on your computer and saves screenshots in `app/build/screenshots`. |
| Swift | Without a Mac, let the pull request test it. The screenshots are attached to the CI run. |

CI runs all of it, on both platforms.

## Where things go

- If it can be decided in Rust, decide it in [`crates/core`](crates/core). That
  code runs on both platforms and is easy to test.
- Hosts only do what the batch says. If Kotlin and Swift would need the same
  `if`, it belongs in Rust.
- Whatever one platform gets, the other gets in the same pull request.

## Rules for `unsafe`

- `crates/core` and `crates/macros` have none.
- Elsewhere, only at a border with another language, and every block says why
  it is sound. Clippy checks that the comment is there, reviewers check that it
  is true.

## Changing the format between Rust and the hosts

Mount operations and values are read by code in four languages. Change all of
them together, and update [`testdata`](testdata).
