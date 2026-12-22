//! The one data format that crosses every boundary: JavaScript to Rust, and
//! Rust to the Kotlin and Swift hosts.
//!
//! A [`Value`] is encoded as a tag byte followed by a little-endian payload:
//!
//! | Tag | Meaning   | Payload                                             |
//! |-----|-----------|-----------------------------------------------------|
//! | 0   | undefined | none                                                |
//! | 1   | null      | none                                                |
//! | 2   | false     | none                                                |
//! | 3   | true      | none                                                |
//! | 4   | number    | `f64`                                               |
//! | 5   | string    | `u32` byte length, then UTF-8                       |
//! | 6   | array     | `u32` count, then each item                         |
//! | 7   | object    | `u32` count, then each key (as in 5, untagged) and value |
//!
//! The C++, Kotlin and Swift implementations must match this one. The vectors
//! in `testdata/value-vectors.txt` are checked against all of them.

use thiserror::Error;

/// Deepest nesting accepted in either direction. Stops cyclic JavaScript
/// objects and hostile input from exhausting the native stack.
pub const MAX_DEPTH: usize = 64;

/// A plain data value, equivalent to what JSON can carry plus `undefined`.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    /// JavaScript `undefined`.
    #[default]
    Undefined,
    /// JavaScript `null`.
    Null,
    /// A boolean.
    Bool(bool),
    /// A number. JavaScript has only `f64`.
    Number(f64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object. Insertion order is kept and keys are expected to be unique.
    Object(Vec<(String, Value)>),
}

/// Why a byte buffer could not be decoded.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum DecodeError {
    /// The buffer ended in the middle of a value.
    #[error("unexpected end of input")]
    UnexpectedEnd,
    /// The buffer has bytes after the value.
    #[error("trailing bytes after value")]
    TrailingBytes,
    /// A tag byte is not in the format.
    #[error("unknown tag {0}")]
    UnknownTag(u8),
    /// A string is not UTF-8.
    #[error("string is not valid UTF-8")]
    InvalidUtf8,
    /// Nesting is deeper than [`MAX_DEPTH`].
    #[error("value is nested more than {MAX_DEPTH} levels deep")]
    TooDeep,
}

impl Value {
    /// Builds an object from key/value pairs.
    pub fn object<K: Into<String>>(entries: impl IntoIterator<Item = (K, Value)>) -> Value {
        Value::Object(entries.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    /// Looks up a key. `None` if this is not an object or lacks the key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The number, if this is one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The string, if this is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The number as a `u32`, if it is exactly one.
    pub fn as_u32(&self) -> Option<u32> {
        self.as_f64()
            .filter(|n| n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(n))
            .map(|n| n as u32)
    }

    /// The items, if this is an array.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// `true` for `undefined` and `null`.
    pub fn is_nullish(&self) -> bool {
        matches!(self, Value::Undefined | Value::Null)
    }

    /// The JavaScript-style name of this value's type, for error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Undefined => "undefined",
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }

    /// Encodes this value into a new buffer.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }

    /// Appends the encoding of this value to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Value::Undefined => out.push(0),
            Value::Null => out.push(1),
            Value::Bool(false) => out.push(2),
            Value::Bool(true) => out.push(3),
            Value::Number(n) => {
                out.push(4);
                out.extend_from_slice(&n.to_le_bytes());
            }
            Value::String(s) => {
                out.push(5);
                put_str(out, s);
            }
            Value::Array(items) => {
                out.push(6);
                put_len(out, items.len());
                for item in items {
                    item.encode_into(out);
                }
            }
            Value::Object(entries) => {
                out.push(7);
                put_len(out, entries.len());
                for (key, value) in entries {
                    put_str(out, key);
                    value.encode_into(out);
                }
            }
        }
    }

    /// Decodes a buffer that holds exactly one value.
    pub fn decode(bytes: &[u8]) -> Result<Value, DecodeError> {
        let mut reader = Reader { bytes };
        let value = reader.value(0)?;
        if reader.bytes.is_empty() { Ok(value) } else { Err(DecodeError::TrailingBytes) }
    }
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    let len = u32::try_from(len).expect("values never hold 4 GiB");
    out.extend_from_slice(&len.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_len(out, s.len());
    out.extend_from_slice(s.as_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], DecodeError> {
        let (head, tail) = self.bytes.split_at_checked(len).ok_or(DecodeError::UnexpectedEnd)?;
        self.bytes = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        Ok(self.take(N)?.try_into().expect("take returned N bytes"))
    }

    fn len(&mut self) -> Result<usize, DecodeError> {
        Ok(u32::from_le_bytes(self.array()?) as usize)
    }

    fn string(&mut self) -> Result<String, DecodeError> {
        let len = self.len()?;
        std::str::from_utf8(self.take(len)?)
            .map(str::to_owned)
            .map_err(|_| DecodeError::InvalidUtf8)
    }

    fn value(&mut self, depth: usize) -> Result<Value, DecodeError> {
        if depth > MAX_DEPTH {
            return Err(DecodeError::TooDeep);
        }
        Ok(match self.array::<1>()?[0] {
            0 => Value::Undefined,
            1 => Value::Null,
            2 => Value::Bool(false),
            3 => Value::Bool(true),
            4 => Value::Number(f64::from_le_bytes(self.array()?)),
            5 => Value::String(self.string()?),
            6 => {
                let count = self.len()?;
                // Every item takes at least one byte, so a count larger than
                // the input cannot make us reserve memory for it.
                let mut items = Vec::with_capacity(count.min(self.bytes.len()));
                for _ in 0..count {
                    items.push(self.value(depth + 1)?);
                }
                Value::Array(items)
            }
            7 => {
                let count = self.len()?;
                let mut entries = Vec::with_capacity(count.min(self.bytes.len() / 5));
                for _ in 0..count {
                    let key = self.string()?;
                    entries.push((key, self.value(depth + 1)?));
                }
                Value::Object(entries)
            }
            tag => return Err(DecodeError::UnknownTag(tag)),
        })
    }
}

macro_rules! from_number {
    ($($ty:ty),*) => {$(
        impl From<$ty> for Value {
            fn from(n: $ty) -> Value { Value::Number(f64::from(n)) }
        }
    )*};
}
from_number!(f64, f32, u32, i32, u16, i16, u8, i8);

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::String(s.to_owned())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::String(s)
    }
}

impl From<Vec<Value>> for Value {
    fn from(items: Vec<Value>) -> Value {
        Value::Array(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn any_value() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Undefined),
            Just(Value::Null),
            any::<bool>().prop_map(Value::Bool),
            // NaN is not equal to itself, so it gets its own test.
            any::<f64>().prop_filter("not NaN", |n| !n.is_nan()).prop_map(Value::Number),
            ".*".prop_map(Value::String),
        ];
        leaf.prop_recursive(5, 64, 8, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..8).prop_map(Value::Array),
                prop::collection::vec((".*", inner), 0..8).prop_map(Value::Object),
            ]
        })
    }

    proptest! {
        #[test]
        fn round_trips(value in any_value()) {
            prop_assert_eq!(Value::decode(&value.encode()), Ok(value));
        }

        #[test]
        fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..256)) {
            let _ = Value::decode(&bytes);
        }

        #[test]
        fn truncation_is_always_an_error(value in any_value(), cut in 0.0..1.0f64) {
            let bytes = value.encode();
            let len = (bytes.len() as f64 * cut) as usize;
            prop_assert!(Value::decode(&bytes[..len]).is_err());
        }
    }

    #[test]
    fn nan_survives() {
        let decoded = Value::decode(&Value::Number(f64::NAN).encode()).unwrap();
        assert!(decoded.as_f64().unwrap().is_nan());
    }

    #[test]
    fn huge_counts_do_not_allocate() {
        let mut bytes = vec![6];
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Value::decode(&bytes), Err(DecodeError::UnexpectedEnd));
    }

    #[test]
    fn deep_nesting_is_rejected() {
        let mut bytes = Vec::new();
        for _ in 0..100_000 {
            bytes.push(6);
            bytes.extend_from_slice(&1u32.to_le_bytes());
        }
        assert_eq!(Value::decode(&bytes), Err(DecodeError::TooDeep));
    }

    #[test]
    fn matches_the_shared_vectors() {
        let expected = [
            Value::Undefined,
            Value::Null,
            Value::Bool(false),
            Value::Bool(true),
            Value::Number(-1.5),
            Value::from("h\u{e9}\u{1f980}"),
            Value::Array(vec![Value::Number(1.0), Value::from("a"), Value::Null]),
            Value::object([
                ("a", Value::Bool(true)),
                ("b", Value::Array(vec![Value::object([("c", Value::Number(2.0))])])),
            ]),
        ];
        let vectors: Vec<Vec<u8>> = include_str!("../../../testdata/value-vectors.txt")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let hex = line.split_whitespace().next().unwrap();
                (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect()
            })
            .collect();
        assert_eq!(vectors.len(), expected.len());
        for (bytes, value) in vectors.iter().zip(&expected) {
            assert_eq!(&value.encode(), bytes, "encoding of {value:?}");
            assert_eq!(Value::decode(bytes).as_ref(), Ok(value));
        }
    }

    #[test]
    fn as_u32_accepts_only_exact_values() {
        assert_eq!(Value::Number(7.0).as_u32(), Some(7));
        for bad in [-1.0, 1.5, 4_294_967_296.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Value::Number(bad).as_u32(), None, "{bad}");
        }
    }
}
