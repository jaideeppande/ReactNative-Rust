# Roadmap

## Works now

- `View`, `Text` (also nested), `Pressable`, `StyleSheet`, `AppRegistry`
- Flexbox, padding, margin, borders, rounded corners, opacity, `overflow: hidden`
- Presses with a pressed state, screen reader and keyboard activation
- Accessibility labels, hints and roles, `testID`, the user's font size
- Timers, promises, `console`, Suspense, error boundaries
- Native modules in Rust, direct or in the background, with generated types
- Rotation and resizing

## Next

1. **Development:** fast refresh, error screen with readable stack traces. For
   now, every change needs a new build.
2. **`ScrollView`**, and with it cancelling presses.
3. **`TextInput`** and the software keyboard.
4. **`Image`.**
5. **Layout tests against Yoga**, to find where we differ from React Native.
6. **Benchmarks** against React Native: start, update, memory, app size.

## Later

Transforms, shadows, animations, right-to-left layout, lists, modals, safe
areas and other device APIs, `fetch`, modules that need a platform API,
a command that creates a new app, published packages.

## Known differences from React Native

- Long press and `hitSlop` are not there yet.
- iOS picks up a changed font size setting only when the app restarts.
- On iOS, a half-transparent border over clipped children shows them.
- Unsupported style properties are ignored with a warning.
