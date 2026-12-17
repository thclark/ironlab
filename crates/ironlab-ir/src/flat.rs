//! The JSON form of a variant that holds a single bare value.
//!
//! The properties of a variant sit beside its `type`. A variant that holds a structure takes
//! the properties of the structure, which the `tag` attribute of serde writes by itself. A
//! variant that holds a bare value, such as a number or a list, has no property to write, so
//! each module here gives the value a name, and `#[serde(with = "flat::values")]` on the
//! variant writes `{"type": "values", "values": [0.0, 1.0]}`.
//!
//! The name is the one by which a property path reaches the value, which the edit model
//! declares.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Declares a module for each name, which reads and writes a value as the property of that
/// name, and whose `Property` describes it to the JSON Schema.
macro_rules! named_values {
    ($( $name:ident ),* $(,)?) => {$(
        pub mod $name {
            use super::*;

            /// The object that holds the value under its name.
            #[derive(Serialize, Deserialize, JsonSchema)]
            #[schemars(inline)]
            pub struct Property<T> {
                $name: T,
            }

            /// Writes the value as the property of this name.
            pub fn serialize<T: Serialize, S: Serializer>(
                value: &T,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                Property { $name: value }.serialize(serializer)
            }

            /// Reads the value from the property of this name.
            pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
                deserializer: D,
            ) -> Result<T, D::Error> {
                Property::deserialize(deserializer).map(|property| property.$name)
            }
        }
    )*};
}

named_values!(
    absolute, artist, constant, count, data, edges, items, labels, panel, per_turn, pitch, rule,
    values, weight, widths, width,
);
