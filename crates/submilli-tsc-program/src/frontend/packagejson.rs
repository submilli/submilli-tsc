//! Port of packagejson/jsonvalue.go, expected.go, exportsorimports.go,
//! validated.go, packagejson.go and cache.go.
//!
//! PORT: Go decodes package.json with JSON v2 reflection. Here each Go type
//! implements `UnmarshalerFrom` (see `json.rs`) with the same v2 semantics:
//! - `Parse` sets `AllowDuplicateNames(true)`, so for a duplicate member the
//!   field is decoded again into the same Go value (the last one wins, with
//!   the Go merge quirks kept: `Expected.Valid` is never reset, and a scalar
//!   `JSONValue` of a different JSON kind is a fatal error).
//! - Every v2 error is fatal. `Parse` then returns zero `Fields` and the
//!   error. The resolver stores such a file with `Parseable == false` and
//!   empty fields, so an invalid file acts like a file with no fields.
//! - Go `any` in `JSONValue.Value` is the `JsonAny` enum.
//! - Go `*collections.OrderedMap` is `Rc<KeyedIndexMap>` (D-080). Go slices and pointers
//!   share their data on copy, so `Rc` keeps that.

use crate::diagnostics::Message;
use crate::frontend::json_ext::unmarshal_struct_fields;
use crate::frontend::prelude::*;
use std::cell::OnceCell;
use submilli_tsc_core::hashing::{KeyedIndexMap, KeyedIndexSet, KeyedState};

// ---------------------------------------------------------------------------
// jsonvalue.go
// ---------------------------------------------------------------------------

// Go: jsonvalue.go:10 JSONValueType
// PORT: a newtype with associated consts so it works in `match` patterns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct JSONValueType(pub i8);

impl JSONValueType {
    pub const NOT_PRESENT: JSONValueType = JSONValueType(0);
    pub const NULL: JSONValueType = JSONValueType(1);
    pub const STRING: JSONValueType = JSONValueType(2);
    pub const NUMBER: JSONValueType = JSONValueType(3);
    pub const BOOLEAN: JSONValueType = JSONValueType(4);
    pub const ARRAY: JSONValueType = JSONValueType(5);
    pub const OBJECT: JSONValueType = JSONValueType(6);

    // Go: jsonvalue.go:22 String
    #[must_use]
    pub fn string(self) -> String {
        match self {
            JSONValueType::NULL => "null".to_string(),
            JSONValueType::STRING => "string".to_string(),
            JSONValueType::NUMBER => "number".to_string(),
            JSONValueType::BOOLEAN => "boolean".to_string(),
            JSONValueType::ARRAY => "array".to_string(),
            JSONValueType::OBJECT => "object".to_string(),
            JSONValueType(t) => format!("unknown({t})"),
        }
    }
}

// PORT: Go `fmt.Stringer`, so `args!` can format the type.
impl std::fmt::Display for JSONValueType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.string())
    }
}

/// Go `any` stored in `JSONValue.Value`.
/// PORT: `Array` and `Object` hold `[]JSONValue` and
/// `*OrderedMap[string, JSONValue]`. `ExportsArray` and `ExportsObject` hold
/// the `ExportsOrImports` forms that `unmarshalJSONValueV2[ExportsOrImports]`
/// stores. An object's members hash under the decoder's keys, the reading
/// program's, in the text's order (D-080).
#[derive(Clone, Debug, Default)]
pub enum JsonAny {
    #[default]
    Nil,
    String(String),
    Number(f64),
    Bool(bool),
    Array(Rc<Vec<JSONValue>>),
    Object(Rc<KeyedIndexMap<String, JSONValue>>),
    ExportsArray(Rc<Vec<ExportsOrImports>>),
    ExportsObject(Rc<KeyedIndexMap<String, ExportsOrImports>>),
}

// Go: jsonvalue.go:41 JSONValue
#[derive(Clone, Debug, Default)]
pub struct JSONValue {
    pub type_: JSONValueType,
    pub value: JsonAny,
}

impl JSONValue {
    // Go: jsonvalue.go:46 IsPresent
    #[must_use]
    pub fn is_present(&self) -> bool {
        self.type_ != JSONValueType::NOT_PRESENT
    }

    // Go: jsonvalue.go:50 IsFalsy
    #[must_use]
    pub fn is_falsy(&self) -> bool {
        match self.type_ {
            JSONValueType::NOT_PRESENT | JSONValueType::NULL => true,
            JSONValueType::STRING => matches!(&self.value, JsonAny::String(s) if s.is_empty()),
            // PORT: Go `v.Value == 0` compares `any(float64)` with `any(int)`.
            // The dynamic types differ, so a number is never falsy in Go.
            JSONValueType::NUMBER => false,
            // Go's type assertion panics on another value: the decoder stores
            // a bool with this type (`unmarshal_json_value_from`; a later
            // duplicate of another kind is a fatal error, which drops the
            // fields), so it does not happen, and such a value is not falsy.
            JSONValueType::BOOLEAN => matches!(&self.value, JsonAny::Bool(false)),
            _ => false,
        }
    }

    // Go: jsonvalue.go:65 AsObject
    /// `None` where Go panics: a value of another type. The callers test the
    /// type first.
    #[must_use]
    pub fn as_object(&self) -> Option<&KeyedIndexMap<String, JSONValue>> {
        match (&self.value, self.type_) {
            (JsonAny::Object(o), JSONValueType::OBJECT) => Some(o),
            _ => None,
        }
    }

    // Go: jsonvalue.go:72 AsArray
    /// `None` where Go panics: a value of another type.
    #[must_use]
    pub fn as_array(&self) -> Option<&[JSONValue]> {
        match (&self.value, self.type_) {
            (JsonAny::Array(a), JSONValueType::ARRAY) => Some(a),
            _ => None,
        }
    }

    // Go: jsonvalue.go:79 AsString
    /// `None` where Go panics: a value of another type.
    #[must_use]
    pub fn as_string(&self) -> Option<&str> {
        match (&self.value, self.type_) {
            (JsonAny::String(s), JSONValueType::STRING) => Some(s),
            _ => None,
        }
    }
}

// Go: jsonvalue.go:88 UnmarshalJSONFrom
impl UnmarshalerFrom for JSONValue {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        self.unmarshal_json_value_from::<JSONValue>(dec)
    }
}

/// Element types of `unmarshalJSONValueFrom[T]`.
/// PORT: stands in for storing `[]T` and `*OrderedMap[string, T]` in `any`.
pub trait JsonValueElement: UnmarshalerFrom + Default + Sized {
    fn wrap_array(elements: Vec<Self>) -> JsonAny;
    fn wrap_object(object: KeyedIndexMap<String, Self>) -> JsonAny;
}

impl JsonValueElement for JSONValue {
    fn wrap_array(elements: Vec<Self>) -> JsonAny {
        JsonAny::Array(Rc::new(elements))
    }
    fn wrap_object(object: KeyedIndexMap<String, Self>) -> JsonAny {
        JsonAny::Object(Rc::new(object))
    }
}

impl JsonValueElement for ExportsOrImports {
    fn wrap_array(elements: Vec<Self>) -> JsonAny {
        JsonAny::ExportsArray(Rc::new(elements))
    }
    fn wrap_object(object: KeyedIndexMap<String, Self>) -> JsonAny {
        JsonAny::ExportsObject(Rc::new(object))
    }
}

impl JSONValue {
    // Go: jsonvalue.go:92 (*JSONValue).unmarshalJSONValueFrom (ts#63902)
    fn unmarshal_json_value_from<T: JsonValueElement>(
        &mut self,
        dec: &mut JsonDecoder<'_>,
    ) -> Result<(), JsonError> {
        let v = self;
        match dec.peek_kind() {
            b'n' => {
                // json.Null.Kind()
                dec.read_token()?;
                v.value = JsonAny::Nil;
                v.type_ = JSONValueType::NULL;
                return Ok(());
            }
            b'"' => {
                v.type_ = JSONValueType::STRING;
                unmarshal_any(dec, &mut v.value)?;
            }
            b'[' => {
                dec.read_token()?;
                let mut elements: Vec<T> = Vec::new();
                while dec.peek_kind() != b']' {
                    let mut element = T::default();
                    json_unmarshal_decode(dec, &mut element)?;
                    elements.push(element);
                }
                dec.read_token()?;
                v.type_ = JSONValueType::ARRAY;
                v.value = T::wrap_array(elements);
            }
            b'{' => {
                let mut object: KeyedIndexMap<String, T> = dec.keys().index_map();
                json_unmarshal_decode(dec, &mut object)?;
                v.type_ = JSONValueType::OBJECT;
                v.value = T::wrap_object(object);
            }
            b't' | b'f' => {
                // json.True.Kind(), json.False.Kind()
                v.type_ = JSONValueType::BOOLEAN;
                unmarshal_any(dec, &mut v.value)?;
            }
            _ => {
                v.type_ = JSONValueType::NUMBER;
                unmarshal_any(dec, &mut v.value)?;
            }
        }
        Ok(())
    }
}

// PORT: the JSON v2 interface arshaler for `json.UnmarshalDecode(dec, &v.Value)`
// with `v.Value` of type `any`. `unmarshalJSONValueV2` handles null, objects
// and arrays itself, so only scalars reach here. A nil value picks the Go
// type from the JSON kind. A non-nil value (from an earlier duplicate
// member) keeps its Go type, so a different JSON kind is an error.
fn unmarshal_any(dec: &mut JsonDecoder<'_>, value: &mut JsonAny) -> Result<(), JsonError> {
    if dec.peek_kind() == b'n' {
        dec.read_token()?;
        *value = JsonAny::Nil;
        return Ok(());
    }
    match value {
        JsonAny::Nil => match dec.peek_kind() {
            b't' | b'f' => {
                let mut b = false;
                let err = b.unmarshal_json_from(dec);
                *value = JsonAny::Bool(b);
                err
            }
            b'"' => {
                let mut s = String::new();
                let err = s.unmarshal_json_from(dec);
                *value = JsonAny::String(s);
                err
            }
            b'0' => {
                let mut n = 0.0;
                let err = n.unmarshal_json_from(dec);
                *value = JsonAny::Number(n);
                err
            }
            // `unmarshalJSONValueV2` decodes objects and arrays itself.
            b'{' | b'[' => Err(JsonError::new(
                "unmarshal_any: an object or an array as a scalar value",
            )),
            _ => {
                // An invalid kind: ReadValue reports the syntax error.
                dec.read_value()?;
                Err(JsonError::new("invalid JSON value"))
            }
        },
        JsonAny::String(s) => s.unmarshal_json_from(dec),
        JsonAny::Bool(b) => b.unmarshal_json_from(dec),
        JsonAny::Number(n) => n.unmarshal_json_from(dec),
        JsonAny::Array(_)
        | JsonAny::ExportsArray(_)
        | JsonAny::Object(_)
        | JsonAny::ExportsObject(_) => {
            // The slice arshaler and `OrderedMap.UnmarshalJSONFrom` both
            // reject a scalar after they consume it.
            dec.skip_value()?;
            Err(JsonError::new(
                "cannot unmarshal JSON scalar into existing array or object",
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// expected.go
// ---------------------------------------------------------------------------

/// The Go `reflect.Kind` of `T` in `Expected[T].ExpectedJSONType`.
/// PORT: a trait in place of reflection.
pub trait ExpectedJsonKind {
    const JSON_TYPE: &'static str;
}

impl ExpectedJsonKind for String {
    const JSON_TYPE: &'static str = "string";
}
impl ExpectedJsonKind for bool {
    const JSON_TYPE: &'static str = "boolean";
}
impl<T> ExpectedJsonKind for Vec<T> {
    const JSON_TYPE: &'static str = "array";
}
impl<V> ExpectedJsonKind for JsonObjectMap<V> {
    const JSON_TYPE: &'static str = "object";
}
impl ExpectedJsonKind for i32 {
    const JSON_TYPE: &'static str = "number";
}
impl ExpectedJsonKind for i64 {
    const JSON_TYPE: &'static str = "number";
}
impl ExpectedJsonKind for u32 {
    const JSON_TYPE: &'static str = "number";
}
impl ExpectedJsonKind for u64 {
    const JSON_TYPE: &'static str = "number";
}
// Go `reflect.Float64` falls to the "unknown" default.
impl ExpectedJsonKind for f64 {
    const JSON_TYPE: &'static str = "unknown";
}

// Go: expected.go:9 Expected
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Expected<T> {
    // PORT: Go `string`; every value is a literal.
    actual_json_type: &'static str,
    pub null: bool,
    pub valid: bool,
    pub value: T,
}

impl<T: UnmarshalerFrom + ExpectedJsonKind + Default + Clone> Expected<T> {
    // Go: expected.go:16 UnmarshalJSON
    // PORT: never fails, like Go. `data` is one complete JSON value; the
    // maps it makes hash under `keys`, the reading program's (D-080).
    pub fn unmarshal_json(&mut self, data: &[u8], keys: &KeyedState) {
        if data == b"null" {
            *self = Expected {
                null: true,
                actual_json_type: "null",
                valid: false,
                value: T::default(),
            };
            return;
        }
        if json_unmarshal(data, &mut self.value, &[], keys).is_ok() {
            self.valid = true;
        }
        self.actual_json_type = match data.first().copied().unwrap_or_default() {
            b'"' => "string",
            b't' | b'f' => "boolean",
            b'[' => "array",
            b'{' => "object",
            _ => "number",
        };
    }

    // Go: expected.go:39 IsPresent
    #[must_use]
    pub fn is_present(&self) -> bool {
        !self.actual_json_type.is_empty()
    }

    // Go: expected.go:43 GetValue
    #[must_use]
    pub fn get_value(&self) -> (T, bool) {
        (self.value.clone(), self.valid)
    }

    // Go: expected.go:47 IsValid
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.valid
    }

    // Go: expected.go:51 ExpectedJSONType
    #[must_use]
    pub fn expected_json_type(&self) -> &'static str {
        T::JSON_TYPE
    }

    // Go: expected.go:69 ActualJSONType
    #[must_use]
    pub fn actual_json_type(&self) -> &'static str {
        self.actual_json_type
    }
}

// PORT: JSON v2 calls a v1 `UnmarshalJSON` method with the raw bytes of the
// next value.
impl<T: UnmarshalerFrom + ExpectedJsonKind + Default + Clone> UnmarshalerFrom for Expected<T> {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        let keys = dec.keys().clone();
        let data = dec.read_value()?;
        self.unmarshal_json(data, &keys);
        Ok(())
    }
}

// Go: expected.go:73 ExpectedOf
#[must_use]
pub fn expected_of<T: ExpectedJsonKind>(value: T) -> Expected<T> {
    Expected {
        value,
        valid: true,
        actual_json_type: T::JSON_TYPE,
        null: false,
    }
}

// ---------------------------------------------------------------------------
// exportsorimports.go
// ---------------------------------------------------------------------------

// Go: exportsorimports.go:8 objectKind
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ObjectKind {
    #[default]
    Unknown,
    Subpaths,
    Conditions,
    Imports,
    Invalid,
}

// Go: exportsorimports.go:18 ExportsOrImports
// PORT: Go embeds `JSONValue`. It is the `json_value` field plus `Deref`.
#[derive(Clone, Debug, Default)]
pub struct ExportsOrImports {
    pub json_value: JSONValue,
    object_kind: ObjectKind,
}

impl std::ops::Deref for ExportsOrImports {
    type Target = JSONValue;
    fn deref(&self) -> &JSONValue {
        &self.json_value
    }
}

// Go: exportsorimports.go:25 UnmarshalJSONFrom
impl UnmarshalerFrom for ExportsOrImports {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        self.json_value
            .unmarshal_json_value_from::<ExportsOrImports>(dec)
    }
}

impl ExportsOrImports {
    // Go: exportsorimports.go:29 AsObject
    /// `None` where Go panics: a value of another type. The callers test the
    /// type first.
    #[must_use]
    pub fn as_object(&self) -> Option<&KeyedIndexMap<String, ExportsOrImports>> {
        match (&self.json_value.value, self.json_value.type_) {
            (JsonAny::ExportsObject(o), JSONValueType::OBJECT) => Some(o),
            _ => None,
        }
    }

    // Go: exportsorimports.go:36 AsArray
    /// `None` where Go panics: a value of another type.
    #[must_use]
    pub fn as_array(&self) -> Option<&[ExportsOrImports]> {
        match (&self.json_value.value, self.json_value.type_) {
            (JsonAny::ExportsArray(a), JSONValueType::ARRAY) => Some(a),
            _ => None,
        }
    }

    // PORT: Go `IsSubpaths`, `IsImports` and `IsConditions` have value
    // receivers, so `initObjectKind` runs on a copy and the result is never
    // cached. This helper does the same on a local copy.
    fn object_kind_of_copy(&self) -> ObjectKind {
        let mut e = self.clone();
        e.init_object_kind();
        e.object_kind
    }

    // Go: exportsorimports.go:43 IsSubpaths
    #[must_use]
    pub fn is_subpaths(&self) -> bool {
        self.object_kind_of_copy() == ObjectKind::Subpaths
    }

    // Go: exportsorimports.go:48 IsImports
    #[must_use]
    pub fn is_imports(&self) -> bool {
        self.object_kind_of_copy() == ObjectKind::Imports
    }

    // Go: exportsorimports.go:53 IsConditions
    #[must_use]
    pub fn is_conditions(&self) -> bool {
        self.object_kind_of_copy() == ObjectKind::Conditions
    }

    // Go: exportsorimports.go:58 initObjectKind
    fn init_object_kind(&mut self) {
        if self.object_kind == ObjectKind::Unknown && self.json_value.type_ == JSONValueType::OBJECT
        {
            if let Some(obj) = self.as_object().filter(|obj| !obj.is_empty()) {
                let (mut seen_dot, mut seen_hash, mut seen_other) = (false, false, false);
                for k in obj.keys() {
                    if let Some(&c) = k.as_bytes().first() {
                        seen_dot = seen_dot || c == b'.';
                        seen_hash = seen_hash || c == b'#';
                        seen_other = seen_other || (c != b'.' && c != b'#');
                        if seen_other && (seen_dot || seen_hash) {
                            self.object_kind = ObjectKind::Invalid;
                            return;
                        }
                    }
                }
                if seen_dot {
                    self.object_kind = ObjectKind::Subpaths;
                    return;
                }
                if seen_hash {
                    self.object_kind = ObjectKind::Imports;
                    return;
                }
            }
            self.object_kind = ObjectKind::Conditions;
        }
    }
}

// ---------------------------------------------------------------------------
// validated.go
// ---------------------------------------------------------------------------

// Go: validated.go:3 TypeValidatedField
pub trait TypeValidatedField {
    fn is_present(&self) -> bool;
    fn is_valid(&self) -> bool;
    fn expected_json_type(&self) -> &'static str;
    fn actual_json_type(&self) -> &'static str;
}

impl<T: UnmarshalerFrom + ExpectedJsonKind + Default + Clone> TypeValidatedField for Expected<T> {
    fn is_present(&self) -> bool {
        Expected::is_present(self)
    }
    fn is_valid(&self) -> bool {
        Expected::is_valid(self)
    }
    fn expected_json_type(&self) -> &'static str {
        Expected::expected_json_type(self)
    }
    fn actual_json_type(&self) -> &'static str {
        Expected::actual_json_type(self)
    }
}

// ---------------------------------------------------------------------------
// packagejson.go
// ---------------------------------------------------------------------------

// Go: packagejson.go:8 HeaderFields
#[derive(Clone, Debug, Default)]
pub struct HeaderFields {
    pub name: Expected<String>,
    pub version: Expected<String>,
    pub type_: Expected<String>,
}

// Go: packagejson.go:14 PathFields
#[derive(Clone, Debug, Default)]
pub struct PathFields {
    pub main: Expected<String>,
    pub types: Expected<String>,
    pub typings: Expected<String>,
    pub types_versions: JSONValue,
    pub imports: ExportsOrImports,
    pub exports: ExportsOrImports,
}

// Go: packagejson.go:24 DependencyFields
#[derive(Clone, Debug, Default)]
pub struct DependencyFields {
    pub dependencies: Expected<JsonObjectMap<String>>,
    pub dev_dependencies: Expected<JsonObjectMap<String>>,
    pub peer_dependencies: Expected<JsonObjectMap<String>>,
    pub optional_dependencies: Expected<JsonObjectMap<String>>,
}

impl DependencyFields {
    // Go: packagejson.go:34 HasDependency
    // HasDependency returns true if the package.json has a dependency with the given name
    // under any of the dependency fields (dependencies, devDependencies, peerDependencies,
    // optionalDependencies).
    #[must_use]
    pub fn has_dependency(&self, name: &str) -> bool {
        if self.dependencies.valid && self.dependencies.value.contains_key(name) {
            return true;
        }
        if self.dev_dependencies.valid && self.dev_dependencies.value.contains_key(name) {
            return true;
        }
        if self.peer_dependencies.valid && self.peer_dependencies.value.contains_key(name) {
            return true;
        }
        if self.optional_dependencies.valid && self.optional_dependencies.value.contains_key(name) {
            return true;
        }
        false
    }

    // Go: packagejson.go:58 RangeDependencies
    // PORT: Go map iteration order is random; `JsonObjectMap` gives the
    // text's order.
    pub fn range_dependencies(&self, mut f: impl FnMut(&str, &str, &str) -> bool) {
        let fields = [
            (&self.dependencies, "dependencies"),
            (&self.dev_dependencies, "devDependencies"),
            (&self.peer_dependencies, "peerDependencies"),
            (&self.optional_dependencies, "optionalDependencies"),
        ];
        for (field, field_name) in fields {
            if field.valid {
                for (name, version) in field.value.iter() {
                    if !f(name, version, field_name) {
                        return;
                    }
                }
            }
        }
    }

    // Go: packagejson.go:89 GetRuntimeDependencyNames
    // PORT: Go ignores `ok`, so a map that failed validation part way still
    // counts. `collections.Set` is a `KeyedIndexSet` under `keys`: its caller
    // walks it, in the order of the fields and of their texts (D-080).
    #[must_use]
    pub fn get_runtime_dependency_names(&self, keys: &KeyedState) -> KeyedIndexSet<String> {
        let deps = &self.dependencies.value;
        let peer_deps = &self.peer_dependencies.value;
        let opt_deps = &self.optional_dependencies.value;
        let count = deps
            .len()
            .saturating_add(peer_deps.len())
            .saturating_add(opt_deps.len());
        let mut names = KeyedIndexSet::with_capacity_and_hasher(count, keys.clone());
        for name in deps.keys() {
            names.insert(name.clone());
        }
        for name in peer_deps.keys() {
            names.insert(name.clone());
        }
        for name in opt_deps.keys() {
            names.insert(name.clone());
        }
        names
    }
}

// Go: packagejson.go:110 Fields
// PORT: Go embeds the three field groups. They are nested fields here, and
// the promoted `DependencyFields` methods forward below.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub header_fields: HeaderFields,
    pub path_fields: PathFields,
    pub dependency_fields: DependencyFields,
    // tsgo#4712. json:"-": only `parse` sets it, from
    // "typescript.contentMapper".
    pub content_mapper: Expected<ContentMapperFields>,
}

// Go: packagejson.go:117 ContentMapperFields (tsgo#4712, ts#64581)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentMapperFields {
    pub exec: Expected<Vec<String>>,
    pub compiler_options: Expected<Vec<String>>,
    pub dynamic_config: Expected<bool>,
    pub output_extensions: Expected<JsonObjectMap<String>>,
}

// PORT: the JSON v2 struct arshaler for `ContentMapperFields` (tags `exec`,
// `compilerOptions`, `dynamicConfig`, `outputExtensions`).
impl UnmarshalerFrom for ContentMapperFields {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        let is_object =
            unmarshal_struct_fields(dec, "packagejson.ContentMapperFields", |name, dec| {
                match name {
                    "exec" => json_unmarshal_decode(dec, &mut self.exec)?,
                    "compilerOptions" => json_unmarshal_decode(dec, &mut self.compiler_options)?,
                    "dynamicConfig" => json_unmarshal_decode(dec, &mut self.dynamic_config)?,
                    "outputExtensions" => {
                        json_unmarshal_decode(dec, &mut self.output_extensions)?;
                    }
                    _ => return Ok(false),
                }
                Ok(true)
            })?;
        if !is_object {
            *self = ContentMapperFields::default();
        }
        Ok(())
    }
}

// Go `reflect.Struct` falls to the "unknown" default.
impl ExpectedJsonKind for ContentMapperFields {
    const JSON_TYPE: &'static str = "unknown";
}

// Go: packagejson.go:124 typeScriptFields (tsgo#4712)
#[derive(Clone, Debug, Default)]
struct TypeScriptFields {
    content_mapper: Expected<ContentMapperFields>,
}

// PORT: the JSON v2 struct arshaler for `typeScriptFields` (tag
// `contentMapper`).
impl UnmarshalerFrom for TypeScriptFields {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        let is_object =
            unmarshal_struct_fields(dec, "packagejson.typeScriptFields", |name, dec| {
                if name != "contentMapper" {
                    return Ok(false);
                }
                json_unmarshal_decode(dec, &mut self.content_mapper)?;
                Ok(true)
            })?;
        if !is_object {
            *self = TypeScriptFields::default();
        }
        Ok(())
    }
}

// Go `reflect.Struct` falls to the "unknown" default.
impl ExpectedJsonKind for TypeScriptFields {
    const JSON_TYPE: &'static str = "unknown";
}

impl Fields {
    // PORT: promoted from the embedded `DependencyFields`.
    #[must_use]
    pub fn has_dependency(&self, name: &str) -> bool {
        self.dependency_fields.has_dependency(name)
    }

    // PORT: promoted from the embedded `DependencyFields`.
    pub fn range_dependencies(&self, f: impl FnMut(&str, &str, &str) -> bool) {
        self.dependency_fields.range_dependencies(f);
    }

    // PORT: promoted from the embedded `DependencyFields`.
    #[must_use]
    pub fn get_runtime_dependency_names(&self, keys: &KeyedState) -> KeyedIndexSet<String> {
        self.dependency_fields.get_runtime_dependency_names(keys)
    }

    /// Decodes the member `name` of the embedded field groups; false for a
    /// name that is not one of their `json:"..."` tags.
    fn unmarshal_member(
        &mut self,
        name: &str,
        dec: &mut JsonDecoder<'_>,
    ) -> Result<bool, JsonError> {
        match name {
            "name" => json_unmarshal_decode(dec, &mut self.header_fields.name)?,
            "version" => json_unmarshal_decode(dec, &mut self.header_fields.version)?,
            "type" => json_unmarshal_decode(dec, &mut self.header_fields.type_)?,
            "main" => json_unmarshal_decode(dec, &mut self.path_fields.main)?,
            "types" => json_unmarshal_decode(dec, &mut self.path_fields.types)?,
            "typings" => json_unmarshal_decode(dec, &mut self.path_fields.typings)?,
            "typesVersions" => json_unmarshal_decode(dec, &mut self.path_fields.types_versions)?,
            "imports" => json_unmarshal_decode(dec, &mut self.path_fields.imports)?,
            "exports" => json_unmarshal_decode(dec, &mut self.path_fields.exports)?,
            "dependencies" => json_unmarshal_decode(dec, &mut self.dependency_fields.dependencies)?,
            "devDependencies" => {
                json_unmarshal_decode(dec, &mut self.dependency_fields.dev_dependencies)?
            }
            "peerDependencies" => {
                json_unmarshal_decode(dec, &mut self.dependency_fields.peer_dependencies)?
            }
            "optionalDependencies" => {
                json_unmarshal_decode(dec, &mut self.dependency_fields.optional_dependencies)?
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The JSON v2 struct arshaler loop shared by `Fields` and the `parse`
/// target: null sets the zero value, names match case-sensitively, unknown
/// members are skipped (`member` returns false), and duplicate names are
/// errors unless `AllowDuplicateNames` is set (then the field is decoded
/// again into the same value).
fn unmarshal_fields_object<T: Default>(
    target: &mut T,
    dec: &mut JsonDecoder<'_>,
    go_type: &str,
    member: impl Fn(&mut T, &str, &mut JsonDecoder<'_>) -> Result<bool, JsonError>,
) -> Result<(), JsonError> {
    match dec.peek_kind() {
        b'n' => {
            dec.read_token()?;
            *target = T::default();
            Ok(())
        }
        b'{' => {
            dec.read_token()?;
            dec.disable_namespace();
            let mut seen = (!dec.options.allow_duplicate_names).then(|| dec.keys().hash_set());
            while dec.peek_kind() != b'}' {
                // The decoder reads only strings as object names.
                let JsonToken::String(name) = dec.read_token()? else {
                    return Err(JsonError::new("an object name that is not a string"));
                };
                if let Some(seen) = &mut seen
                    && !seen.insert(name.clone())
                {
                    return Err(JsonError::new(format!(
                        "duplicate object member name {name:?}"
                    )));
                }
                if !member(target, &name, dec)? {
                    dec.skip_value()?;
                }
            }
            dec.read_token()?;
            Ok(())
        }
        _ => {
            dec.skip_value()?;
            Err(JsonError::new(format!(
                "cannot unmarshal JSON value into Go {go_type}"
            )))
        }
    }
}

// PORT: the JSON v2 struct arshaler for `Fields` with its `json:"..."` tags.
// `ContentMapper` is `json:"-"`, so "contentMapper" is an unknown member.
impl UnmarshalerFrom for Fields {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        unmarshal_fields_object(self, dec, "packagejson.Fields", Fields::unmarshal_member)
    }
}

// Go: packagejson.go:128 Parse
// PORT: Go returns `(Fields{}, err)` on error. The `Result` carries the same
// information; callers use `unwrap_or_default()` for the zero `Fields`.
// tsgo#4712: Go decodes into an anonymous struct that embeds the three field
// groups and adds `TypeScript Expected[typeScriptFields] json:"typescript"`.
// The maps of the fields hash under `keys`, the reading program's (D-080).
pub fn parse(data: &[u8], keys: &KeyedState) -> Result<Fields, JsonError> {
    let mut parsed = ParsedFields::default();
    json_unmarshal(data, &mut parsed, &[json_allow_duplicate_names(true)], keys)?;
    // Go `typeScript, _ := parsed.TypeScript.GetValue()`: the value is used
    // even when it is not valid.
    let (type_script, _) = parsed.type_script.get_value();
    let mut f = parsed.fields;
    f.content_mapper = type_script.content_mapper;
    Ok(f)
}

/// The anonymous Go struct that `Parse` decodes into (tsgo#4712).
#[derive(Default)]
struct ParsedFields {
    fields: Fields,
    type_script: Expected<TypeScriptFields>,
}

impl UnmarshalerFrom for ParsedFields {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        unmarshal_fields_object(self, dec, "struct", |this, name, dec| {
            if name == "typescript" {
                json_unmarshal_decode(dec, &mut this.type_script)?;
                return Ok(true);
            }
            this.fields.unmarshal_member(name, dec)
        })
    }
}

// ---------------------------------------------------------------------------
// cache.go
// ---------------------------------------------------------------------------

// Go: cache.go:13 typeScriptVersion
/// Go's process-wide `typeScriptVersion`, parsed where it is read (once per
/// package.json with `typesVersions`): no global. The constant version
/// parses; were it not to, it is the zero version.
fn type_script_version() -> Version {
    try_parse_version(crate::core::version()).unwrap_or_default()
}

// Go: cache.go:15 PackageJson
// PORT: Go `sync.Once` plus the `versionPaths` and `versionTraces` fields is
// one `OnceCell`. Go embeds `Fields`; `Deref` promotes it.
#[derive(Clone, Debug, Default)]
pub struct PackageJson {
    pub fields: Fields,
    pub parseable: bool,
    pub version_paths: OnceCell<(VersionPaths, Vec<DiagnosticAndArgs>)>,
}

impl std::ops::Deref for PackageJson {
    type Target = Fields;
    fn deref(&self) -> &Fields {
        &self.fields
    }
}

// Go: cache.go:23 diagnosticAndArgs
// PORT: Go `[]any` args are already strings here (`args!`).
#[derive(Clone, Debug)]
pub struct DiagnosticAndArgs {
    message: &'static Message,
    args: Vec<String>,
}

impl PackageJson {
    // Go: cache.go:28 GetVersionPaths
    // PORT: Go `trace func(m, args ...any)` is an optional boxed closure.
    pub fn get_version_paths(
        &self,
        trace: Option<Box<dyn Fn(&'static Message, Vec<String>)>>,
    ) -> VersionPaths {
        let (version_paths, version_traces) = self
            .version_paths
            .get_or_init(|| self.compute_version_paths());
        if let Some(trace) = trace {
            for msg in version_traces {
                trace(msg.message, msg.args.clone());
            }
        }
        version_paths.clone()
    }

    /// The size of the traces that `get_version_paths` replays to a tracer at
    /// each call (one for each `typesVersions` key before the one that
    /// matches): the bytes of their arguments, plus one for each. A
    /// resolution that traces charges it at each load (D-077).
    #[must_use]
    pub fn version_trace_bytes(&self) -> usize {
        let (_, version_traces) = self
            .version_paths
            .get_or_init(|| self.compute_version_paths());
        version_traces.iter().fold(0, |total: usize, trace| {
            trace.args.iter().fold(total.saturating_add(1), |sum, arg| {
                sum.saturating_add(arg.len())
            })
        })
    }

    // PORT: the body of the Go `p.once.Do` closure in GetVersionPaths.
    fn compute_version_paths(&self) -> (VersionPaths, Vec<DiagnosticAndArgs>) {
        let mut version_traces = Vec::new();
        let types_versions = &self.fields.path_fields.types_versions;
        if types_versions.type_ == JSONValueType::NOT_PRESENT {
            version_traces.push(DiagnosticAndArgs {
                message: diag::X_package_json_does_not_have_a_0_field,
                args: args!["typesVersions"],
            });
            return (VersionPaths::default(), version_traces);
        }
        if types_versions.type_ != JSONValueType::OBJECT {
            version_traces.push(DiagnosticAndArgs {
                message: diag::Expected_type_of_0_field_in_package_json_to_be_1_got_2,
                args: args!["typesVersions", "object", types_versions.type_.string()],
            });
            return (VersionPaths::default(), version_traces);
        }

        version_traces.push(DiagnosticAndArgs {
            message:
                diag::X_package_json_has_a_typesVersions_field_with_version_specific_path_mappings,
            args: args!["typesVersions"],
        });

        let type_script_version = type_script_version();
        for (key, value) in types_versions.as_object().into_iter().flatten() {
            let (key_range, ok) = try_parse_version_range(key);
            if !ok {
                version_traces.push(DiagnosticAndArgs {
                    message: diag::X_package_json_has_a_typesVersions_entry_0_that_is_not_a_valid_semver_range,
                    args: args![key],
                });
                continue;
            }
            if key_range.test(&type_script_version) {
                if value.type_ != JSONValueType::OBJECT {
                    version_traces.push(DiagnosticAndArgs {
                        message: diag::Expected_type_of_0_field_in_package_json_to_be_1_got_2,
                        args: args![
                            format!("typesVersions['{key}']"),
                            "object",
                            value.type_.string()
                        ],
                    });
                    return (VersionPaths::default(), version_traces);
                }
                // An object JSONValue holds an object (Go's type assertion
                // panics on another value; see `JSONValue::as_object`).
                let JsonAny::Object(paths_json) = &value.value else {
                    return (VersionPaths::default(), version_traces);
                };
                let version_paths = VersionPaths {
                    version: key.clone(),
                    paths_json: Some(paths_json.clone()),
                    paths: OnceCell::new(),
                };
                return (version_paths, version_traces);
            }
        }

        version_traces.push(DiagnosticAndArgs {
            message:
                diag::X_package_json_does_not_have_a_typesVersions_entry_that_matches_version_0,
            args: args![crate::core::version_major_minor()],
        });
        (VersionPaths::default(), version_traces)
    }
}

// Go: cache.go:88 VersionPaths
// PORT: Go caches `paths` through a pointer field. Copies made before the
// first `GetPaths` call do not share the cache; `OnceCell` clones the same.
#[derive(Clone, Debug, Default)]
pub struct VersionPaths {
    pub version: String,
    paths_json: Option<Rc<KeyedIndexMap<String, JSONValue>>>,
    paths: OnceCell<KeyedIndexMap<String, Option<Vec<String>>>>,
}

impl VersionPaths {
    // Go: cache.go:94 Exists
    #[must_use]
    pub fn exists(&self) -> bool {
        !self.version.is_empty() && self.paths_json.is_some()
    }

    /// The size of the table `get_paths` builds: the bytes of each key and of
    /// each string of its array, plus one for each key and element. A
    /// resolution builds and scans the table at each load of the package's
    /// directory and charges this first (D-077).
    #[must_use]
    pub fn table_bytes(&self) -> usize {
        let Some(paths_json) = self.paths_json.as_ref().filter(|_| self.exists()) else {
            return 0;
        };
        paths_json.iter().fold(0, |total: usize, (key, value)| {
            let elements =
                value
                    .as_array()
                    .unwrap_or_default()
                    .iter()
                    .fold(0, |sum: usize, element| {
                        sum.saturating_add(element.as_string().map_or(0, str::len))
                            .saturating_add(1)
                    });
            total
                .saturating_add(key.len())
                .saturating_add(1)
                .saturating_add(elements)
        })
    }

    // Go: cache.go:98 GetPaths
    #[must_use]
    pub fn get_paths(&self) -> Option<&KeyedIndexMap<String, Option<Vec<String>>>> {
        if !self.exists() {
            return None;
        }
        let paths_json = self.paths_json.as_ref()?;
        Some(self.paths.get_or_init(|| {
            // The table hashes under the keys of the object it comes from.
            let mut paths = KeyedIndexMap::with_capacity_and_hasher(
                paths_json.len(),
                paths_json.hasher().clone(),
            );
            for (key, value) in paths_json.iter() {
                if value.type_ != JSONValueType::ARRAY {
                    continue;
                }
                let arr = value.as_array().unwrap_or_default();
                let slice: Vec<String> = arr
                    .iter()
                    .map(|path| path.as_string().unwrap_or_default().to_string())
                    .collect();
                paths.insert(key.clone(), Some(slice));
            }
            paths
        }))
    }
}

// Go: cache.go:182 InfoCacheEntry
// PORT: Go `*InfoCacheEntry` is `Rc<InfoCacheEntry>`; a nil entry is `None`
// at the call site, so the nil-receiver checks are gone.
#[derive(Clone, Debug, Default)]
pub struct InfoCacheEntry {
    pub package_directory: String,
    pub directory_exists: bool,
    pub contents: Option<Rc<PackageJson>>,
}

impl InfoCacheEntry {
    // Go: cache.go:188 Exists
    #[must_use]
    pub fn exists(&self) -> bool {
        self.contents.is_some()
    }

    // Go: cache.go:192 GetContents
    #[must_use]
    pub fn get_contents(&self) -> Option<&Rc<PackageJson>> {
        self.contents.as_ref()
    }

    // Go: cache.go:140 GetDirectory (at 673a5f17d713; removed by ts#64159)
    #[must_use]
    pub fn get_directory(&self) -> &str {
        &self.package_directory
    }

    // Go: cache.go:208 WithPackageDirectory
    // WithPackageDirectory returns an entry whose PackageDirectory matches the
    // caller's value. The package.json info cache is keyed by the canonical
    // path of the package.json file, but multiple callers may look up the same
    // package.json using directory paths that differ only by a trailing
    // separator (e.g. "node_modules/preact/compat" vs
    // "node_modules/preact/compat/"). Because the cache uses first-writer-wins
    // semantics, a later caller may receive an entry whose PackageDirectory
    // doesn't match its own candidate path. Downstream code compares the
    // candidate against PackageDirectory, so we must return a corrected
    // shallow copy when they diverge.
    // See https://github.com/microsoft/TypeScript/pull/50740.
    #[must_use]
    pub fn with_package_directory(self: &Rc<Self>, package_directory: &str) -> Rc<InfoCacheEntry> {
        if self.package_directory == package_directory {
            return self.clone();
        }
        Rc::new(InfoCacheEntry {
            package_directory: package_directory.to_string(),
            directory_exists: self.directory_exists,
            contents: self.contents.clone(),
        })
    }
}

// Go: cache.go:219 InfoCache
// PORT: Go `collections.SyncMap` is a `RefCell` map. The cache is shared as
// `Rc<InfoCache>`, so its methods take `&self`.
// The table hashes under the program's keys and keeps insertion order, so
// `range` walks it in an order that does not depend on the keys (D-080).
#[derive(Debug)]
pub struct InfoCache {
    cache: RefCell<KeyedIndexMap<Path, Rc<InfoCacheEntry>>>,
    current_directory: String,
    use_case_sensitive_file_names: bool,
    /// The keys of `cache`, for a copy of a lent table.
    keys: KeyedState,
}

// Go: cache.go:224 NewInfoCache
#[must_use]
pub fn new_info_cache(
    current_directory: &str,
    use_case_sensitive_file_names: bool,
    keys: &KeyedState,
) -> InfoCache {
    InfoCache {
        cache: RefCell::new(keys.index_map()),
        keys: keys.clone(),
        current_directory: current_directory.to_string(),
        use_case_sensitive_file_names,
    }
}

// Go: packagejson/cache.go:230 (*InfoCache).Clone (ts#64519)
/// A new cache table with the entries of this one. The entries are shared;
/// later entries of either cache are not in the other.
impl Clone for InfoCache {
    fn clone(&self) -> Self {
        InfoCache {
            // A lent table copies as empty: the copy is a cache.
            cache: RefCell::new(
                self.cache
                    .read(Clone::clone)
                    .unwrap_or_else(|| self.keys.index_map()),
            ),
            current_directory: self.current_directory.clone(),
            use_case_sensitive_file_names: self.use_case_sensitive_file_names,
            keys: self.keys.clone(),
        }
    }
}

impl InfoCache {
    // Go: cache.go:247 Get
    // PERF (modpath1): the lookup uses the key text, which is
    // `package_json_path` itself for a rooted normal name on a
    // case-sensitive file system (`to_path_cow`, Go `PathKey`), so a hit
    // copies nothing.
    #[must_use]
    pub fn get(&self, package_json_path: &str) -> Option<Rc<InfoCacheEntry>> {
        let key = to_path_cow(
            package_json_path,
            &self.current_directory,
            self.use_case_sensitive_file_names,
        );
        self.cache.read(|cache| cache.get(&*key).cloned()).flatten()
    }

    // Go: cache.go:254 Set
    // PORT: Go `LoadOrStore`: the first stored entry wins and is returned.
    pub fn set(&self, package_json_path: &str, info: Rc<InfoCacheEntry>) -> Rc<InfoCacheEntry> {
        let key = to_path(
            package_json_path,
            &self.current_directory,
            self.use_case_sensitive_file_names,
        );
        // A lent table keeps nothing; the entry stays the one given.
        self.cache
            .write(|cache| cache.entry(key).or_insert_with(|| info.clone()).clone())
            .unwrap_or(info)
    }

    // Go: cache.go:259 Range
    // PORT: Go `SyncMap.Range` allows writes to the map from `f`. The entries
    // are copied first, so `f` can call `set` without a `RefCell` panic. The
    // order is the order of the first sets (Go's is not defined). The cache
    // holds no nil entry.
    pub fn range(&self, mut f: impl FnMut(&Path, &Rc<InfoCacheEntry>) -> bool) {
        let entries: Vec<(Path, Rc<InfoCacheEntry>)> = self
            .cache
            .read(|cache| {
                cache
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        for (key, value) in &entries {
            if !f(key, value) {
                return;
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod info_cache_tests {
    use super::*;

    // SAF-017 (D-080): the maps of a package.json hash under the reading
    // program's keys, and they keep the text's order, so the runtime
    // dependency names come in the order of the fields and their members.
    #[test]
    fn a_package_json_takes_the_programs_keys_and_keeps_its_order() {
        let keys = submilli_tsc_core::hashing::KeyedState::from_entropy().unwrap();
        let text = concat!(
            r#"{"name":"p","dependencies":{"z":"1","a":"1"},"#,
            r#""peerDependencies":{"m":"1","a":"1"},"optionalDependencies":{"b":"1"},"#,
            r#""exports":{"./x":"./x.js","./a":"./a.js"}}"#,
        )
        .as_bytes();
        let fields = parse(text, &keys).unwrap();
        let names = fields.get_runtime_dependency_names(&keys);
        assert_eq!(names.iter().collect::<Vec<_>>(), ["z", "a", "m", "b"]);
        assert!(names.hasher() == &keys);
        let exports = fields.path_fields.exports.as_object().unwrap();
        assert_eq!(exports.keys().collect::<Vec<_>>(), ["./x", "./a"]);
        assert!(exports.hasher() == &keys);
        let cache = new_info_cache("/p", true, &keys);
        assert!(cache.cache.borrow().hasher() == &keys);
        let copy = cache.clone();
        assert!(copy.cache.borrow().hasher() == &keys);
        drop(cache);
        assert!(copy.cache.borrow().is_empty());
    }

    /// The entry of the package.json `{ "name": name }` in `/p/<dir>`.
    fn entry(dir: &str, name: &str) -> Rc<InfoCacheEntry> {
        let fields = parse(
            format!(r#"{{ "name": "{name}" }}"#).as_bytes(),
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
        )
        .unwrap_or_default();
        Rc::new(InfoCacheEntry {
            package_directory: format!("/p/{dir}"),
            directory_exists: true,
            contents: Some(Rc::new(PackageJson {
                fields,
                parseable: true,
                ..Default::default()
            })),
        })
    }

    /// The `name` field of the package.json of `entry`.
    fn name(entry: &InfoCacheEntry) -> Option<String> {
        let contents = entry.contents.as_ref()?;
        Some(contents.fields.header_fields.name.get_value().0)
    }

    // followups32: Go `InfoCache.Set` (packagejson/cache.go:190
    // `LoadOrStore`) keeps the first stored entry. The pending reads of the
    // parse workers went with the threads (DEL-006).
    #[test]
    fn set_keeps_the_first_entry() {
        let cache = new_info_cache(
            "/p",
            true,
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
        );
        let stored = cache.set("/p/b/package.json", entry("b", "b-first"));
        assert_eq!(name(&stored).as_deref(), Some("b-first"));
        let again = cache.set("/p/b/package.json", entry("b", "b-second"));
        assert!(Rc::ptr_eq(&again, &stored), "set keeps the first entry");
        let got = cache.get("/p/b/package.json").expect("the entry of b");
        assert!(Rc::ptr_eq(&got, &stored));
        assert!(cache.get("/p/c/package.json").is_none());
        let mut entries = 0;
        cache.range(|_, _| {
            entries += 1;
            true
        });
        assert_eq!(entries, 1);
    }
}

// PORT: Go decodes `packagejson.DependencyFields` by reflection with the
// JSON v2 default struct rules. Only this file decodes that
// struct on its own (project/ata/discovertypings.rs). The impl is here, with the
// type: project is in the upper crate (orphan rule). The four fields
// are `packagejson.Expected`, which never fails.
impl UnmarshalerFrom for DependencyFields {
    fn unmarshal_json_from(&mut self, dec: &mut JsonDecoder<'_>) -> Result<(), JsonError> {
        let is_object =
            unmarshal_struct_fields(dec, "packagejson.DependencyFields", |name, dec| {
                match name {
                    "dependencies" => json_unmarshal_decode(dec, &mut self.dependencies)?,
                    "devDependencies" => json_unmarshal_decode(dec, &mut self.dev_dependencies)?,
                    "peerDependencies" => {
                        json_unmarshal_decode(dec, &mut self.peer_dependencies)?;
                    }
                    "optionalDependencies" => {
                        json_unmarshal_decode(dec, &mut self.optional_dependencies)?;
                    }
                    _ => return Ok(false),
                }
                Ok(true)
            })?;
        if !is_object {
            *self = DependencyFields::default();
        }
        Ok(())
    }
}
