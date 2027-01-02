//! The prelude's `Error` classes as upstream's SUB-2953 declares them
//! (`f03bc722`, `crates/interpreter/src/runtime/prelude/error.rs`, engine
//! 0.6.11): `Error` and its five subclasses of JavaScript are each a class
//! and a `const` of the interface of its constructor, which a program calls
//! with `new` and without. The declarations of the contract pin (0.6.10)
//! have the classes alone: [`with_constructor_values`] adds the rest to
//! them, and gives a prelude that has them as it is.

use serde_json::{Value, json};

/// The classes that are values too: `declare_constructor`'s callers.
pub const CLASSES: [&str; 6] = [
    "Error",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "TypeError",
    "URIError",
];

/// The prelude `prelude`, a `PackageDeclaration`'s JSON, with the values of
/// the names of [`CLASSES`], their interfaces and the host functions of
/// those interfaces' signatures.
pub fn with_constructor_values(mut prelude: Value) -> Value {
    if prelude["values"].get("Error").is_some() {
        return prelude;
    }
    for class in CLASSES {
        let interface = format!("{class}Constructor");
        let key = format!("submilli:prelude#{interface}");
        let parameters = json!([
            {
                "name": "message", "ty": "String", "default": { "String": "" },
                "optional": true, "rest": false
            },
            {
                "name": "options",
                "ty": { "Union": ["Undefined", reference("InterfaceRef", "ErrorOptions")] },
                "default": "Undefined", "optional": true, "rest": false
            }
        ]);
        let value = json!([{
            "name": "value", "ty": "Unknown", "default": "Undefined",
            "optional": true, "rest": false
        }]);
        let instance = reference("ClassRef", class);
        prelude["values"][class] = symbol(
            class,
            &format!("submilli:prelude#{class}"),
            &json!({ "Const": {
                "ty": reference("InterfaceRef", &interface),
                "doc": doc(&format!("The `{class}` constructor."))
            } }),
        );
        for (name, member, parameters, result) in [
            (class, "<call>", &parameters, &instance),
            (class, "<new>", &parameters, &instance),
            ("isError", "isError", &value, &json!("Boolean")),
        ] {
            let key = format!("{key}#{member}");
            prelude["values"][&key] = symbol(
                name,
                &key,
                &json!({ "Function": {
                    "generics": generics(), "params": parameters, "ret": result,
                    "type_predicate": null, "doc": null
                } }),
            );
        }
        let signature = |parameters: &Value, result: &Value, predicate: Value, text: &str| {
            json!({
                "optional": false, "generics": generics(), "params": parameters,
                "ret": result, "predicate": predicate, "doc": doc(text)
            })
        };
        let is_error = json!({
            "parameter_index": 0, "asserted_type": reference("ClassRef", "Error")
        });
        let mut declared = json!({
            "generics": generics(),
            "methods": { "isError": signature(
                &value,
                &json!("Boolean"),
                is_error,
                "Returns `true` when `value` is an `Error` instance.",
            ) },
            "call": signature(
                &parameters,
                &instance,
                Value::Null,
                &format!("Construct a `{class}`, as `new {class}(message, options)` does."),
            ),
            "construct": signature(
                &parameters,
                &instance,
                Value::Null,
                &format!("Construct a `{class}`."),
            ),
            "properties": {}, "index": null, "dispatch": "Static",
            "doc": doc(&format!("Constructor object for `{class}`."))
        });
        if class != "Error" {
            declared["extends"] = json!([reference("InterfaceRef", "ErrorConstructor")]);
        }
        prelude["types"][&interface] = symbol(&interface, &key, &json!({ "Interface": declared }));
    }
    prelude
}

/// A symbol of the prelude, declared at no span of a source.
fn symbol(name: &str, mangled: &str, kind: &Value) -> Value {
    json!({
        "name": name, "mangled_name": mangled,
        "declaration_span": { "file": u32::MAX, "start": 0, "end": 0 }, "kind": kind
    })
}

/// A reference of the kind `kind` to the prelude's type `name`.
fn reference(kind: &str, name: &str) -> Value {
    json!({ kind: {
        "mangled": format!("submilli:prelude#{name}"), "package": "submilli:prelude",
        "name": name, "args": []
    } })
}

fn generics() -> Value {
    json!({ "names": [], "constraints": {} })
}

fn doc(summary: &str) -> Value {
    json!({
        "span": { "file": u32::MAX, "start": 0, "end": 0 }, "summary": summary, "params": [],
        "returns": null, "capabilities": [], "throws": [], "deprecated": null,
        "examples": [], "unknown_tags": []
    })
}
