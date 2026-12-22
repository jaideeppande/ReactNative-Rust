# Ferrous Native

React Native, with a Rust core.

You write apps in JavaScript or TypeScript, with React and the components you
know from React Native. They show real Android and iOS widgets. Everything in
between, which React Native does in C++, Java and Objective-C, is one small
Rust core that both platforms share.

```tsx
import { AppRegistry, NativeModules, Pressable, Text } from 'ferrous-native';
import { useState } from 'react';

function Counter() {
  const [count, setCount] = useState(0);
  return (
    <Pressable onPress={() => setCount(count + 1)}>
      <Text>{NativeModules.Primes.isPrime(count) ? 'Prime' : 'Not prime'}: {count}</Text>
    </Pressable>
  );
}

AppRegistry.registerComponent('Counter', () => Counter);
```

Native modules are plain Rust, and their TypeScript types are generated:

```rust
#[native_module]
impl Primes {
    /// Whether `n` is a prime number.
    pub fn is_prime(&self, n: u32) -> bool { … }
}
```

> [!WARNING]
> This is the first milestone, not something to ship. There is no scrolling, no
> images and no text input yet. See [what works](docs/roadmap.md).

## Goals

In this order:

1. **Safety.** Memory errors in a UI core crash other people's apps. All logic
   is safe Rust. `unsafe` is limited to the borders with JavaScript, Java and C.
2. **Simplicity.** One tree, one layout, one diff, one batch of changes per
   update. A newcomer should be able to read the whole core in an afternoon.
3. **Native modules in Rust**, once for both platforms.
4. **Speed.** We will not claim any before there are benchmarks.

## Try it

You need [Rust](https://rustup.rs), Node 22.18 or newer, CMake and Ninja.

```sh
npm install
npm run bundle                  # JavaScript to Hermes bytecode
scripts/fetch-hermes.sh host    # builds Hermes, takes a few minutes, once
cargo test --workspace
```

This runs the real [counter app](examples/counter), without a phone.

**Android** needs the Android SDK, and `ANDROID_HOME` set to it:

```sh
cd examples/counter/android
./gradlew installDebug          # on a connected device or running emulator
./gradlew phoneDebugAndroidTest # tests it on an emulator that Gradle starts
```

**iOS** needs a Mac with Xcode and [XcodeGen](https://github.com/yonaskolb/XcodeGen):

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
scripts/fetch-hermes.sh ios
cd examples/counter/ios && xcodegen && open Counter.xcodeproj
```

No Mac? Every pull request builds the iOS app and tests it on a simulator, and
attaches screenshots.

## Read more

- [How it works](docs/architecture.md)
- [Why it works that way](docs/decisions.md)
- [What works, and what is next](docs/roadmap.md)
- [Contributing](CONTRIBUTING.md)

[MIT licensed](LICENSE). Not affiliated with Meta or the React Native project.
