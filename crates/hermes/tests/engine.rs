//! Tests against a real Hermes.
#![allow(missing_docs)]

use std::cell::RefCell;
use std::rc::Rc;

use ferrous_native_core::Value;
use ferrous_native_hermes::Runtime;

fn runtime(source: &str) -> Runtime {
    let mut runtime = Runtime::new(64 << 20).unwrap();
    runtime.define("echo", |args| Ok(args[0].clone())).unwrap();
    runtime.evaluate(source.as_bytes(), "test.js").unwrap();
    runtime
}

#[test]
fn every_kind_of_value_survives_a_round_trip() {
    let mut runtime = runtime("function same(v) { return echo(v); }");
    let value = Value::object([
        ("undefined", Value::Undefined),
        ("null", Value::Null),
        ("bools", Value::Array(vec![true.into(), false.into()])),
        ("numbers", Value::Array(vec![(-0.5).into(), f64::MAX.into(), f64::INFINITY.into()])),
        ("text", "h\u{e9}llo \u{1f980} \0 nul".into()),
        ("empty", Value::object::<String>([])),
    ]);
    assert_eq!(runtime.call("same", vec![value.clone()]).unwrap(), value);
}

#[test]
fn values_match_the_shared_vectors_in_javascript() {
    let mut runtime = runtime("function json(v) { return JSON.stringify(v); }");
    for line in include_str!("../../../testdata/value-vectors.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let (hex, json) = line.split_once(' ').unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let value = Value::decode(&bytes).unwrap();
        let expected = if json == "undefined" {
            Value::Undefined
        } else {
            // Let Hermes normalize the escapes in the vector file.
            runtime
                .evaluate(
                    format!("function normal() {{ return JSON.stringify({json}); }}").as_bytes(),
                    "v.js",
                )
                .unwrap();
            runtime.call("normal", vec![]).unwrap()
        };
        assert_eq!(runtime.call("json", vec![value]).unwrap(), expected);
    }
}

#[test]
fn uncaught_errors_have_a_message_and_a_stack() {
    let mut runtime = runtime("function explode() { throw new TypeError('boom'); }");
    let error = runtime.call("explode", vec![]).unwrap_err();
    assert!(error.message.contains("boom"), "{error:?}");
    assert!(error.stack.contains("explode"), "{error:?}");
    // The engine still works afterwards.
    assert!(runtime.call("echo", vec![1.into()]).is_ok());
}

#[test]
fn syntax_errors_and_missing_functions_are_errors() {
    let mut runtime = runtime("");
    assert!(runtime.evaluate(b"function (", "bad.js").is_err());
    assert!(runtime.call("nope", vec![]).unwrap_err().message.contains("nope"));
}

#[test]
fn rust_errors_and_panics_can_be_caught_in_javascript() {
    let mut runtime = Runtime::new(64 << 20).unwrap();
    runtime.define("fails", |_| Err("no luck".into())).unwrap();
    runtime.define("panics", |_| panic!("bug")).unwrap();
    runtime
        .evaluate(
            b"function attempt(name) { try { globalThis[name](); } catch (e) { return e.message; } }",
            "test.js",
        )
        .unwrap();
    assert_eq!(runtime.call("attempt", vec!["fails".into()]).unwrap(), "no luck".into());
    assert_eq!(
        runtime.call("attempt", vec!["panics".into()]).unwrap(),
        "native code panicked: bug".into()
    );
}

#[test]
fn values_that_are_not_data_are_refused() {
    let mut runtime = runtime(
        "const loop = {}; loop.self = loop;
         const bad = { fn: () => {}, symbol: Symbol(), big: 1n, loop };
         function send(kind) { try { echo(bad[kind]); } catch (e) { return e.message; } }",
    );
    for (kind, reason) in [
        ("fn", "functions"),
        ("symbol", "symbols"),
        ("big", "bigints"),
        ("loop", "contains itself"),
    ] {
        let message = runtime.call("send", vec![kind.into()]).unwrap();
        assert!(message.as_str().unwrap().contains(reason), "{kind}: {message:?}");
    }
}

#[test]
fn unpaired_surrogates_do_not_break_the_bridge() {
    let mut runtime = runtime("function broken() { return echo('a\\ud800b'); }");
    let text = runtime.call("broken", vec![]).unwrap();
    assert!(text.as_str().unwrap().starts_with('a'), "{text:?}");
}

#[test]
fn getters_cannot_corrupt_the_encoding() {
    let mut runtime = runtime(
        "function shrink() {
           const list = [0, 1, 2, 3];
           Object.defineProperty(list, 0, { get() { list.length = 1; return 'x'; } });
           try { return echo(list); } catch (e) { return 'threw'; }
         }",
    );
    // Either outcome is fine. Crashing or misreading is not.
    let result = runtime.call("shrink", vec![]).unwrap();
    assert!(matches!(result, Value::Array(_) | Value::String(_)), "{result:?}");
}

#[test]
fn microtasks_run_when_drained() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = Runtime::new(64 << 20).unwrap();
    let sink = Rc::clone(&log);
    runtime
        .define("log", move |args| {
            sink.borrow_mut().push(args[0].clone());
            Ok(Value::Undefined)
        })
        .unwrap();
    runtime
        .evaluate(b"Promise.resolve().then(() => log('later')); log('now');", "test.js")
        .unwrap();
    assert_eq!(*log.borrow(), ["now".into()]);
    runtime.drain_microtasks().unwrap();
    assert_eq!(*log.borrow(), ["now".into(), "later".into()]);
}

#[test]
fn many_runtimes_can_live_and_die() {
    for i in 0..20 {
        let mut runtime = runtime("function id(x) { return x; }");
        assert_eq!(runtime.call("id", vec![i.into()]).unwrap(), i.into());
    }
}
