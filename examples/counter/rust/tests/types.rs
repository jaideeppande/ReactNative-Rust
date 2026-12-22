//! Keeps the TypeScript types in step with the Rust modules.
#![allow(missing_docs)]

use std::path::Path;

use ferrous_native::module::typescript;

/// Run with `UPDATE_TYPES=1` to write the file instead of checking it.
#[test]
fn typescript_types_are_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/native-modules.d.ts");
    let specs: Vec<_> = counter::modules().iter().map(|module| module.spec()).collect();
    let expected = typescript(&specs);
    if std::env::var_os("UPDATE_TYPES").is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(actual, expected, "run `UPDATE_TYPES=1 cargo test -p counter --test types`");
}
