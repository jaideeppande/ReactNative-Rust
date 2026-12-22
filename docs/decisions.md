# Decisions

What we chose, and what would make us choose again. Add to this file when a
pull request makes a choice that a newcomer would question.

## JavaScript apps, not Rust apps

People come for React and its ecosystem. Rust UI frameworks already exist.

## The API of React Native, with new internals

Code that only uses JavaScript APIs should move over with little change.
Libraries with native code need new native code. Being compatible with React
Native's native interfaces would mean keeping its architecture.

## Keep React, Hermes and Metro

They are good, maintained, and not where the problems are. Hermes compiles
ahead of time and starts fast. We use the binaries Meta publishes for phones,
which can only run bytecode of exactly their version, so
[`fetch-hermes.sh`](../scripts/fetch-hermes.sh) pins everything together.

## One batch of bytes, not many calls

Calls between languages are slow and easy to get wrong. One encoded batch per
update keeps the interface to a handful of functions, makes every update
atomic, and lets tests replay it without a phone. Revisit if profiling shows
that encoding dominates.

## A mutable tree that is compared with the screen

React Native's Fabric keeps immutable trees so that several threads can commit.
We have one thread that commits, so a mutable tree and a snapshot of what is on
screen are enough. A property test checks that a simulated screen always
matches the tree. Revisit for layout on the UI thread.

## Hosts in Kotlin and Swift, not Rust

Calling UIKit and Android views from Rust is possible, but needs `unsafe` or
JNI for every property, and few people can review it. The hosts are small and
make no decisions, so there is little logic to share.

## Taffy, not Yoga

Taffy is safe Rust, and also does CSS grid. The risk is that some layouts
differ from React Native. We set React Native's defaults (such as
`flexDirection: 'column'`) ourselves, and want a test suite that compares with
Yoga before 1.0.

## Presses are recognized in Rust

It makes them behave the same on both platforms and testable without one. The
cost is that hosts must cooperate once native scrolling arrives, because a
scroll has to cancel a press.

## React Native's Babel preset

Metro uses `@react-native/metro-babel-transformer`, because Hermes needs some
transforms, and libraries expect the others.
