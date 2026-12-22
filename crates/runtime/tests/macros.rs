//! The module macros, used the way an app would.
#![allow(missing_docs)]

use std::sync::atomic::{AtomicU32, Ordering};

use ferrous_native::module::typescript;
use ferrous_native::{JsObject, Module, ModuleError, Value, native_module};

#[derive(Debug, JsObject)]
pub struct User {
    pub full_name: String,
    pub age: Option<u32>,
}

/// Remembers users.
#[derive(Default)]
pub struct Users {
    count: AtomicU32,
}

#[native_module]
impl Users {
    /// Not callable from JavaScript, because it has no `&self`.
    pub fn new() -> Users {
        Users::default()
    }

    fn private(&self) -> u32 {
        self.count.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Adds a user.
    /// Returns how many there are.
    pub fn add_user(&self, new_user: User) -> Result<u32, String> {
        if new_user.full_name.is_empty() {
            return Err("a user needs a name".into());
        }
        Ok(self.private())
    }

    #[background]
    pub fn find(&self, name: String, limit: Option<u32>) -> Vec<User> {
        vec![User { full_name: name, age: limit }]
    }
}

#[test]
fn calls_convert_arguments_and_results() {
    let users = Users::new();
    let ada = Value::object([("fullName", "Ada".into())]);
    assert_eq!(users.call("addUser", std::slice::from_ref(&ada)), Ok(1.into()));
    assert_eq!(users.call("addUser", &[ada]), Ok(2.into()));
    assert_eq!(
        users.call("find", &["Bo".into(), 3.into()]),
        Ok(Value::Array(vec![Value::object([("fullName", "Bo".into()), ("age", 3.into())])]))
    );
}

#[test]
fn mistakes_are_explained() {
    let users = Users::new();
    let error = |args: &[Value]| users.call("addUser", args).unwrap_err().to_string();
    assert_eq!(error(&[]), "argument `newUser`: expected object, got undefined");
    assert_eq!(
        error(&[Value::object([("fullName", 5.into())])]),
        "argument `newUser`: property `fullName`: expected string, got number"
    );
    assert_eq!(error(&[Value::object([("fullName", "".into())])]), "a user needs a name");
    for hidden in ["private", "new", "add_user"] {
        assert_eq!(users.call(hidden, &[]), Err(ModuleError::UnknownMethod(hidden.into())));
    }
}

#[test]
fn typescript_describes_everything() {
    assert_eq!(
        typescript(&[Users::new().spec()]),
        "\
// Generated from Rust by Ferrous Native. Do not edit.
import 'ferrous-native';

declare module 'ferrous-native' {
  interface NativeModuleTypes {
    Users: {
      /**
       * Adds a user.
       * Returns how many there are.
       */
      addUser(newUser: { fullName: string; age?: number | null }): number;
      find(name: string, limit?: number | null): Promise<Array<{ fullName: string; age?: number | null }>>;
    };
  }
}
"
    );
}
