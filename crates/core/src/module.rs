//! Native modules: Rust code that JavaScript can call.
//!
//! Most people write modules with the `#[native_module]` macro, which
//! implements [`Module`] and describes it well enough to generate TypeScript
//! types.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use thiserror::Error;

use crate::value::Value;

/// A set of functions callable from JavaScript.
pub trait Module: Send + Sync + 'static {
    /// Describes the module and its methods.
    fn spec(&self) -> ModuleSpec;

    /// Calls a method. Background methods are called on a worker thread, all
    /// others on the JavaScript thread.
    fn call(&self, method: &str, args: &[Value]) -> Result<Value, ModuleError>;
}

/// Describes a [`Module`].
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleSpec {
    /// The name JavaScript uses.
    pub name: &'static str,
    /// Documentation, copied to the TypeScript types.
    pub docs: &'static str,
    /// The callable methods.
    pub methods: Vec<MethodSpec>,
}

/// Describes one method of a [`Module`].
#[derive(Clone, Debug, PartialEq)]
pub struct MethodSpec {
    /// The name JavaScript uses.
    pub name: &'static str,
    /// Documentation, copied to the TypeScript types.
    pub docs: &'static str,
    /// Argument names and TypeScript types.
    pub args: Vec<(&'static str, String)>,
    /// The TypeScript return type, without any `Promise`.
    pub returns: String,
    /// Runs on a worker thread and returns a promise.
    pub background: bool,
}

/// A failed module call. JavaScript sees it as an `Error`.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ModuleError {
    /// No module has this name.
    #[error("native module `{0}` is not registered")]
    UnknownModule(String),
    /// The module has no such method.
    #[error("native module has no method `{0}`")]
    UnknownMethod(String),
    /// An argument has the wrong type.
    #[error("argument `{name}`: {problem}")]
    InvalidArgument {
        /// The argument's name.
        name: &'static str,
        /// What is wrong with it.
        problem: String,
    },
    /// The method itself failed.
    #[error("{0}")]
    Failed(String),
}

/// A Rust type that can be read from a JavaScript value.
pub trait FromValue: Sized {
    /// Converts, or explains what was expected.
    fn from_value(value: &Value) -> Result<Self, String>;
}

/// A Rust type that can become a JavaScript value.
pub trait IntoValue {
    /// Converts.
    fn into_value(self) -> Value;
}

/// A Rust type with a TypeScript equivalent.
pub trait TsType {
    /// The TypeScript type expression.
    fn ts_type() -> String;

    /// Whether a property of this type may be left out.
    fn is_optional() -> bool {
        false
    }
}

/// What a module method may return: a plain value, or a `Result` whose error
/// is thrown in JavaScript.
pub trait MethodReturn {
    /// Converts to the result of the call.
    fn into_call_result(self) -> Result<Value, ModuleError>;
    /// The TypeScript return type.
    fn ts_return() -> String;
}

impl<T: IntoValue + TsType> MethodReturn for T {
    fn into_call_result(self) -> Result<Value, ModuleError> {
        Ok(self.into_value())
    }
    fn ts_return() -> String {
        T::ts_type()
    }
}

impl<T: IntoValue + TsType, E: std::fmt::Display> MethodReturn for Result<T, E> {
    fn into_call_result(self) -> Result<Value, ModuleError> {
        self.map(IntoValue::into_value).map_err(|error| ModuleError::Failed(error.to_string()))
    }
    fn ts_return() -> String {
        T::ts_type()
    }
}

/// Reads argument `index`. Missing arguments read as `undefined`, as in
/// JavaScript.
pub fn argument<T: FromValue>(
    args: &[Value],
    index: usize,
    name: &'static str,
) -> Result<T, ModuleError> {
    T::from_value(args.get(index).unwrap_or(&Value::Undefined))
        .map_err(|problem| ModuleError::InvalidArgument { name, problem })
}

/// Reads a property of an object, for `#[derive(JsObject)]`.
pub fn property<T: FromValue>(value: &Value, name: &str) -> Result<T, String> {
    if !matches!(value, Value::Object(_)) {
        return Err(expected("object", value));
    }
    T::from_value(value.get(name).unwrap_or(&Value::Undefined))
        .map_err(|problem| format!("property `{name}`: {problem}"))
}

fn expected(what: &str, got: &Value) -> String {
    format!("expected {what}, got {}", got.type_name())
}

macro_rules! simple_type {
    ($ty:ty, $ts:literal, $read:expr) => {
        impl FromValue for $ty {
            fn from_value(value: &Value) -> Result<Self, String> {
                #[allow(clippy::redundant_closure_call)]
                ($read)(value).ok_or_else(|| expected($ts, value))
            }
        }
        impl IntoValue for $ty {
            fn into_value(self) -> Value {
                Value::from(self)
            }
        }
        impl TsType for $ty {
            fn ts_type() -> String {
                $ts.into()
            }
        }
    };
}

simple_type!(bool, "boolean", Value::as_bool);
simple_type!(f64, "number", Value::as_f64);
simple_type!(f32, "number", |v: &Value| v.as_f64().map(|n| n as f32));
simple_type!(String, "string", |v: &Value| v.as_str().map(str::to_owned));

macro_rules! integer_type {
    ($($ty:ty),*) => {$(
        impl FromValue for $ty {
            fn from_value(value: &Value) -> Result<Self, String> {
                let n = value.as_f64().ok_or_else(|| expected("number", value))?;
                // Out-of-range and fractional numbers would be changed
                // silently by `as`, so they are errors instead.
                if n.fract() == 0.0 && n >= f64::from(<$ty>::MIN) && n <= f64::from(<$ty>::MAX) {
                    Ok(n as $ty)
                } else {
                    Err(format!("{n} is not a valid {}", stringify!($ty)))
                }
            }
        }
        impl IntoValue for $ty {
            fn into_value(self) -> Value { Value::from(self) }
        }
        impl TsType for $ty {
            fn ts_type() -> String { "number".into() }
        }
    )*};
}
integer_type!(u8, i8, u16, i16, u32, i32);

impl FromValue for Value {
    fn from_value(value: &Value) -> Result<Self, String> {
        Ok(value.clone())
    }
}
impl IntoValue for Value {
    fn into_value(self) -> Value {
        self
    }
}
impl TsType for Value {
    fn ts_type() -> String {
        "unknown".into()
    }
}

impl IntoValue for () {
    fn into_value(self) -> Value {
        Value::Undefined
    }
}
impl TsType for () {
    fn ts_type() -> String {
        "void".into()
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: &Value) -> Result<Self, String> {
        if value.is_nullish() { Ok(None) } else { T::from_value(value).map(Some) }
    }
}
impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Value {
        self.map_or(Value::Null, IntoValue::into_value)
    }
}
impl<T: TsType> TsType for Option<T> {
    fn ts_type() -> String {
        format!("{} | null", T::ts_type())
    }
    fn is_optional() -> bool {
        true
    }
}

impl<T: FromValue> FromValue for Vec<T> {
    fn from_value(value: &Value) -> Result<Self, String> {
        value
            .as_array()
            .ok_or_else(|| expected("array", value))?
            .iter()
            .enumerate()
            .map(|(i, item)| T::from_value(item).map_err(|problem| format!("item {i}: {problem}")))
            .collect()
    }
}
impl<T: IntoValue> IntoValue for Vec<T> {
    fn into_value(self) -> Value {
        Value::Array(self.into_iter().map(IntoValue::into_value).collect())
    }
}
impl<T: TsType> TsType for Vec<T> {
    fn ts_type() -> String {
        format!("Array<{}>", T::ts_type())
    }
}

/// Generates TypeScript declarations that give `NativeModules` its types.
pub fn typescript(specs: &[ModuleSpec]) -> String {
    let specs: BTreeMap<_, _> = specs.iter().map(|spec| (spec.name, spec)).collect();
    let mut out = String::from(
        "// Generated from Rust by Ferrous Native. Do not edit.\n\
         import 'ferrous-native';\n\n\
         declare module 'ferrous-native' {\n  interface NativeModuleTypes {\n",
    );
    for spec in specs.values() {
        write_docs(&mut out, 4, spec.docs);
        let _ = writeln!(out, "    {}: {{", spec.name);
        for method in &spec.methods {
            write_docs(&mut out, 6, method.docs);
            // Only trailing optional arguments can be left out.
            let required = method
                .args
                .iter()
                .rposition(|(_, ty)| !ty.ends_with(" | null"))
                .map_or(0, |i| i + 1);
            let args: Vec<String> = method
                .args
                .iter()
                .enumerate()
                .map(|(i, (name, ty))| {
                    format!("{name}{}: {ty}", if i < required { "" } else { "?" })
                })
                .collect();
            let returns = if method.background {
                format!("Promise<{}>", method.returns)
            } else {
                method.returns.clone()
            };
            let _ = writeln!(out, "      {}({}): {returns};", method.name, args.join(", "));
        }
        out.push_str("    };\n");
    }
    out.push_str("  }\n}\n");
    out
}

fn write_docs(out: &mut String, indent: usize, docs: &str) {
    if docs.is_empty() {
        return;
    }
    // A stray `*/` in the docs would end the comment early.
    let docs = docs.replace("*/", "*\\/");
    let pad = " ".repeat(indent);
    let _ = writeln!(out, "{pad}/**");
    for line in docs.lines() {
        let _ = writeln!(out, "{}", format!("{pad} * {}", line.trim()).trim_end());
    }
    let _ = writeln!(out, "{pad} */");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_reject_lossy_numbers() {
        assert_eq!(u8::from_value(&255.into()), Ok(255));
        assert!(u8::from_value(&256.into()).is_err());
        assert!(i32::from_value(&1.5.into()).is_err());
        assert!(u32::from_value(&f64::NAN.into()).is_err());
        assert!(u32::from_value(&"1".into()).is_err());
    }

    #[test]
    fn nested_errors_say_where() {
        let value = Value::Array(vec![1.into(), "x".into()]);
        assert_eq!(
            argument::<Vec<f64>>(&[value], 0, "points").unwrap_err().to_string(),
            "argument `points`: item 1: expected number, got string"
        );
    }

    #[test]
    fn missing_arguments_are_undefined() {
        assert_eq!(argument::<Option<f64>>(&[], 0, "x"), Ok(None));
        assert!(argument::<f64>(&[], 0, "x").is_err());
    }

    #[test]
    fn both_return_styles_work() {
        assert_eq!(1.5f64.into_call_result(), Ok(Value::Number(1.5)));
        assert_eq!(Err::<f64, _>("no").into_call_result(), Err(ModuleError::Failed("no".into())));
        assert_eq!(<Result<(), String>>::ts_return(), "void");
    }
}
