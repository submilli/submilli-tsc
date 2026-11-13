//! Concrete value shapes that need a Wasm subtype emission.

use std::collections::BTreeMap;
use std::fmt;

use crate::{ObjectField, Type};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Shape {
    Object {
        fields: BTreeMap<String, ObjectField>,
        index: Option<crate::IndexSignature>,
        /// The signatures beside `index`, as on `Type::Object`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more_indexes: Vec<crate::IndexSignature>,
    },
    Array(Box<Type>),
    /// Lowers to `$Array`; no distinct Wasm type is emitted.
    Tuple(crate::types::TupleType),
    Union(Vec<Type>),
}

impl Shape {
    pub fn from_type(ty: &Type) -> Option<Shape> {
        match ty {
            Type::Object {
                fields,
                index,
                more_indexes,
            } => Some(Shape::Object {
                more_indexes: more_indexes.clone(),
                index: index.clone(),
                fields: fields.clone(),
            }),
            Type::Array(elem) => Some(Shape::Array(elem.clone())),
            Type::Tuple(elements) => Some(Shape::Tuple(elements.clone())),
            Type::Union(members) => Some(Shape::Union(members.clone())),
            _ => None,
        }
    }

    /// Deduplication key — matches `Type`'s display so identical shapes across modules compare equal.
    pub fn canonical_display(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shape::Object {
                fields,
                index,
                more_indexes,
            } => Type::Object {
                more_indexes: more_indexes.clone(),
                fields: fields.clone(),
                index: index.clone(),
            }
            .fmt(f),
            // Mirrors `Type`'s array arm — `canonical_display` is a dedup key
            // compared against it.
            Shape::Array(elem) => match &**elem {
                Type::Union(_)
                | Type::Function { .. }
                | Type::Conditional { .. }
                | Type::Intersection(_) => write!(f, "({elem})[]"),
                _ => write!(f, "{elem}[]"),
            },
            Shape::Tuple(elements) => Type::Tuple(elements.clone()).fmt(f),
            Shape::Union(members) => {
                for (i, m) in members.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" | ")?;
                    }
                    match m {
                        Type::Function { .. } => write!(f, "({m})")?,
                        _ => write!(f, "{m}")?,
                    }
                }
                Ok(())
            }
        }
    }
}
