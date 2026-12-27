//! Row `host-generics` (the operator's O-98: the runtime's rule; PRF-009):
//! a call of a host function that checks what it gives against its type
//! argument needs one the runtime can check, an error of the lowering
//! (STC0127) as a checked cast's is (`casts`, D-1013): the question is of the
//! lowered type.
//!
//! The functions are upstream's (`stdlib/checked_call.rs` at the contract
//! pin, `checked_call`), told by their mangled names, so by any import:
//!
//! - `submilli:llm`'s `call` and `batch` and `submilli:agents`' `run` send
//!   the JSON Schema of the type argument with the request (**schema
//!   calls**): it is required, and is a type JSON has values of. A schema
//!   is written out whole (no reference), so a recursive type has none, nor
//!   has one whose schema is past [`MAX_SCHEMA_BYTES`]. Upstream's code
//!   generator writes the schema and fails on a type it has none for, an
//!   internal failure, so the walk is of its `json_schema`: over the
//!   checker's type, whose members are resolved.
//! - `submilli:session`'s `get` tests the stored value as a checked cast
//!   does. `unknown` written out asks for a test that cannot be; with no
//!   type argument the read is `unknown`, for the program to narrow.
//!
//! Each tests its value by the type's run-time test, so a type
//! [`Lowerer::untested_part`] finds a part of is an error too. A bare type
//! parameter is the caller's to answer for: the runtime reads the schema
//! the caller's type argument has, and throws a `TypeError` where it has
//! none; so does a function read as a value and called elsewhere.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::{MangledName, Type, mangle};

use super::casts::Untested;
use super::script::{Lowerer, Step, Stop};
use crate::diagnostic::Stc;
use crate::prelude::{
    ElementFlags, LiteralValue, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags,
    SymbolId, TypeData, TypeFlags, TypeId,
};

/// The most bytes a request carries of a schema (upstream's
/// `MAX_SCHEMA_BYTES`, the runtime's `DEFAULT_MAX_PROMPT_BYTES`).
const MAX_SCHEMA_BYTES: u64 = 256 * 1024;

/// How deep a type's schema nests before it is taken as one that does not
/// end (`interface N<T> { n?: N<T[]> }`, whose every level is another type);
/// the runtime parses no answer that deep (`serde_json`'s 128 levels).
const MAX_SCHEMA_DEPTH: usize = 200;

/// A host function that checks what it gives against its type argument.
struct HostCall {
    /// Its name as an error writes it.
    callee: &'static str,
    /// A call of it, as a repair shows one.
    example: &'static str,
    /// What gives the value unchecked.
    alternative: &'static str,
    /// Whether it sends the type argument's JSON Schema.
    sends_schema: bool,
}

/// The host function `mangled` names, if it is one of the row's.
fn host_call(mangled: &MangledName) -> Option<HostCall> {
    let of = |package: &str, name: &str| *mangled == mangle::package_symbol(package, name);
    if of("submilli:llm", "call") {
        return Some(HostCall {
            callee: "llm.call",
            example: "llm.call<Severity>(model, prompt)",
            alternative: "call `llm.text(model, prompt)` for the text of the answer",
            sends_schema: true,
        });
    }
    if of("submilli:llm", "batch") {
        return Some(HostCall {
            callee: "llm.batch",
            example: "llm.batch<Severity>(model, prompts)",
            alternative: "call `llm.texts(model, prompts)` for the texts of the answers",
            sends_schema: true,
        });
    }
    if of("submilli:agents", "run") {
        return Some(HostCall {
            callee: "agents.run",
            example: "agents.run<Report>(agent, input)",
            alternative: "call `agents.runText(agent, input)` for the text of the answer",
            sends_schema: true,
        });
    }
    if of("submilli:session", "get") {
        return Some(HostCall {
            callee: "session.get",
            example: "session.get<Progress>(key)",
            alternative: "write no type argument and test the `unknown` value it gives",
            sends_schema: false,
        });
    }
    None
}

/// Why a type has no JSON Schema: the part of it, by its path from the
/// type, what the part is, and what to write for it.
struct NoSchema {
    path: String,
    why: String,
    repair: &'static str,
}

/// What a value of JSON is, for a part that is none.
const DATA: &str = "use a type of data: an object of fields, an array, a primitive";

impl Lowerer<'_, '_> {
    /// The row's error of the call `node` of the function `mangled`, which
    /// resolved to `signature` at the type arguments `lowered`, if it is a
    /// host function that cannot check its type argument.
    pub(super) fn check_host_generic(
        &mut self,
        node: Node,
        mangled: &MangledName,
        signature: Option<SignatureId>,
        lowered: &[Type],
    ) -> Step<()> {
        let Some(host) = host_call(mangled) else {
            return Ok(());
        };
        let argument = signature
            .and_then(|resolved| self.checker.resolved_type_arguments(resolved))
            .and_then(|arguments| arguments.first().copied());
        // (A defence: each function of the row has its type parameter.)
        let (Some(argument), Some(ty)) = (argument, lowered.first()) else {
            return Ok(());
        };
        let ast = self.ast;
        let written = node.type_arguments(ast).iter().next();
        let at = written.unwrap_or_else(|| node.expression(ast));
        // (A written `never` has row `generic-limits`' error, STC0077.)
        if written.is_some() && self.checker.ty(argument).flags.intersects(TypeFlags::NEVER) {
            return Ok(());
        }
        let HostCall {
            callee,
            example,
            alternative,
            sends_schema,
        } = host;
        if *ty.peel() == Type::Unknown {
            let (message, help) = match written {
                Some(_) => (
                    format!("`{callee}<unknown>` checks nothing"),
                    "every value is an `unknown`, so there is no type to check the value against",
                ),
                None if sends_schema => (
                    format!("`{callee}` needs a type argument"),
                    "it asks for an answer of the type and checks the answer against it, and neither a type argument nor the type expected of the call names one",
                ),
                None => return Ok(()),
            };
            let repair = format!("write the type you expect, `{example}`, or {alternative}");
            return Err(self.host_generic_error(at, message, help.to_string(), repair));
        }
        // The caller's type argument answers for a bare type parameter.
        if self
            .checker
            .ty(argument)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return Ok(());
        }
        if sends_schema {
            let problem = self.schema_problem(argument);
            if let Some((why, repair)) = problem {
                let (text, inferred) = self.argument_text(argument, written);
                return Err(self.host_generic_error(
                    at,
                    format!("`{callee}` cannot ask for the type `{text}`: {why}"),
                    format!("`{callee}` sends the JSON Schema of its type argument with the request, and checks the answer against the type{inferred}"),
                    format!("{repair}, or {alternative}"),
                ));
            }
        }
        if let Some(untested) = self.untested_part(ty) {
            let (text, inferred) = self.argument_text(argument, written);
            let part = match &untested {
                Untested::Erased(part)
                | Untested::Class(part)
                | Untested::Callable(part)
                | Untested::Instance(part) => part.to_string(),
            };
            return Err(self.host_generic_error(
                at,
                format!("`{callee}` cannot check its value against `{text}`"),
                format!(
                    "the run-time test of a type does not tell `{}`{inferred}",
                    crate::quoting::shortened(&part)
                ),
                format!("{DATA} (`{example}`), or {alternative}"),
            ));
        }
        Ok(())
    }

    /// The text of the type argument `argument`, and, where none is
    /// `written`, where it comes from.
    fn argument_text(&mut self, argument: TypeId, written: Option<Node>) -> (String, String) {
        let text = crate::quoting::shortened(&self.type_text(argument));
        let inferred = match written {
            Some(_) => String::new(),
            None => format!(
                "; no type argument is written, so the type expected of the call gives `{text}`"
            ),
        };
        (text, inferred)
    }

    /// Why `argument` has no JSON Schema a request carries, and what to
    /// write; asked once per type.
    fn schema_problem(&mut self, argument: TypeId) -> Option<(String, &'static str)> {
        if let Some(known) = self.schema_problems.get(&argument) {
            return known.clone();
        }
        let problem = match self.json_schema_size(argument, &mut SchemaWalk::default()) {
            Err(no_schema) => {
                let part = if no_schema.path.is_empty() {
                    "it".to_string()
                } else {
                    format!("`{}`", crate::quoting::shortened(&no_schema.path))
                };
                Some((format!("{part} is {}", no_schema.why), no_schema.repair))
            }
            Ok(size) if size > MAX_SCHEMA_BYTES => Some((
                format!(
                    "its schema is {size} bytes, written out, and a request carries {MAX_SCHEMA_BYTES}"
                ),
                "name a smaller type",
            )),
            Ok(_) => None,
        };
        self.schema_problems.insert(argument, problem.clone());
        problem
    }

    /// The error of a call of the row at `at`: what is wrong, why, and what
    /// to write.
    fn host_generic_error(
        &mut self,
        at: Node,
        message: String,
        help: String,
        repair: String,
    ) -> Stop {
        match self.span(at) {
            Ok(span) => self.reject(at, Stc::HostGeneric, message, help, (span, repair)),
            Err(stop) => stop,
        }
    }

    /// The bytes of the JSON Schema upstream writes for the checker's type
    /// `t`, within the types `walk` has open; each type once, so the walk is
    /// linear in the types it reaches though the schema is written out.
    fn json_schema_size(&mut self, t: TypeId, walk: &mut SchemaWalk) -> Result<u64, NoSchema> {
        if let Some(size) = walk.sizes.get(&t) {
            return Ok(*size);
        }
        let ty = self.checker.ty(t);
        let flags = ty.flags;
        let size = if flags.intersects(TypeFlags::ANY) {
            // (The error that made it is its own, or row `any-ban`'s.)
            0
        } else if flags.intersects(TypeFlags::ENUM_LIKE) {
            return Err(walk.none(
                "an enum, whose schema the runtime does not write",
                "write the union of its values (`\"low\" | \"high\"`)",
            ));
        } else if flags.intersects(TypeFlags::UNKNOWN | TypeFlags::NON_PRIMITIVE) {
            return Err(walk.none(
                "a type of any value, which a schema says nothing of",
                "name the type you expect there",
            ));
        } else if flags.intersects(TypeFlags::BIG_INT_LIKE) {
            return Err(walk.none(
                "a `bigint`, which JSON has no form of",
                "use a `number`, or a `string` of its digits",
            ));
        } else if flags.intersects(TypeFlags::NEVER) {
            return Err(walk.none("a `never`, which has no value", DATA));
        } else if flags.intersects(TypeFlags::UNDEFINED | TypeFlags::VOID) {
            return Err(walk.none(
                "an `undefined`, which JSON has no form of",
                "use `null`, or an optional property",
            ));
        } else if flags.intersects(TypeFlags::BOOLEAN) {
            text_size(r#"{"type":"boolean"}"#)
        } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            self.template_schema_size(t, walk)?
        } else if flags.intersects(TypeFlags::NULL) {
            text_size(r#"{"type":"null"}"#)
        } else if let TypeData::Literal(literal) = &ty.data
            && let Some(value) = literal.value.as_ref()
        {
            text_size(r#"{"const":}"#).saturating_add(literal_size(value))
        } else if flags
            .intersects(TypeFlags::STRING | TypeFlags::NUMBER | TypeFlags::STRING_MAPPING)
        {
            text_size(r#"{"type":"string"}"#)
        } else if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION | TypeFlags::OBJECT) {
            if walk.open.len() >= MAX_SCHEMA_DEPTH && !self.repeats_a_declaration(&walk.open) {
                return Err(walk.none(
                    "a type nested deeper than the 200 levels a schema is written for",
                    "name a shallower type",
                ));
            }
            if walk.open.len() >= MAX_SCHEMA_DEPTH || !walk.open.insert(t) {
                return Err(walk.none(
                    "a type that holds itself, and a schema is written out whole",
                    "write its levels out, as many as you need",
                ));
            }
            let size = if flags.intersects(TypeFlags::UNION) {
                self.union_schema_size(t, walk)
            } else if flags.intersects(TypeFlags::INTERSECTION) {
                self.intersection_schema_size(t, walk)
            } else {
                self.object_schema_size(t, walk)
            }?;
            walk.open.remove(&t);
            size
        } else if flags.intersects(TypeFlags::INSTANTIABLE) {
            return Err(walk.of_a_type_parameter());
        } else {
            return Err(walk.none("a value JSON has no form of", DATA));
        };
        walk.sizes.insert(t, size);
        Ok(size)
    }

    /// [`Self::json_schema_size`] of a template literal type: a pattern, each
    /// character of its texts written as an escape.
    fn template_schema_size(&mut self, t: TypeId, walk: &SchemaWalk) -> Result<u64, NoSchema> {
        let TypeData::TemplateLiteral(template) = &self.checker.ty(t).data else {
            return Ok(0);
        };
        let texts: u64 = template
            .texts
            .iter()
            .map(|text| text_size(text).saturating_mul(7))
            .fold(0, u64::saturating_add);
        let types = template.types.clone();
        for part in types.iter() {
            if self.is_number_domain(*part) {
                return Err(walk.none(
                    "a template of a number, whose text no pattern of a schema tells",
                    "use a `string`, and test it in code",
                ));
            }
            if !self.is_text(*part) {
                return Err(walk.of_a_type_parameter());
            }
        }
        // (A string's pattern is `[\\s\\S]*`; any other part's, `(?:true|false)`
        // among them, is shorter than 32 bytes.)
        let holes = types
            .iter()
            .map(|&part| {
                let flags = self.checker.ty(part).flags;
                if flags.intersects(TypeFlags::STRING) {
                    9
                } else {
                    32
                }
            })
            .fold(0, u64::saturating_add);
        Ok(texts.saturating_add(holes).saturating_add(64))
    }

    /// Whether two of the types `open` are of one declaration, as the levels
    /// of a type that holds itself at other type arguments are.
    fn repeats_a_declaration(&self, open: &FxHashSet<TypeId>) -> bool {
        let mut declared: FxHashSet<SymbolId> = FxHashSet::default();
        open.iter().any(|&t| {
            let symbol = self.checker.ty(t).symbol;
            !symbol.is_nil() && !self.checker.is_array_or_tuple_type(t) && !declared.insert(symbol)
        })
    }

    /// Whether the type `t` of a template's part is one a pattern of its
    /// texts is written of: a string's or a boolean's, a union, or a brand
    /// of a string.
    fn is_text(&self, t: TypeId) -> bool {
        let ty = self.checker.ty(t);
        let text = TypeFlags::STRING_LIKE | TypeFlags::BOOLEAN_LIKE;
        ty.flags.intersects(text | TypeFlags::UNION)
            || (ty.flags.intersects(TypeFlags::INTERSECTION)
                && ty
                    .types()
                    .iter()
                    .any(|&member| self.checker.ty(member).flags.intersects(text)))
    }

    /// Whether the type `t` of a template's part or of an index signature's
    /// key holds a number's texts.
    fn is_number_domain(&self, t: TypeId) -> bool {
        let mut pending = vec![t];
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(next) = pending.pop() {
            if !seen.insert(next) {
                continue;
            }
            let ty = self.checker.ty(next);
            if ty.flags.intersects(TypeFlags::NUMBER | TypeFlags::BIG_INT) {
                return true;
            }
            if ty.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend_from_slice(ty.types());
            } else if let TypeData::TemplateLiteral(template) = &ty.data {
                pending.extend(template.types.iter());
            }
        }
        false
    }

    /// [`Self::json_schema_size`] of a union: of its members but
    /// `undefined`, which an answer has no form of.
    fn union_schema_size(&mut self, t: TypeId, walk: &mut SchemaWalk) -> Result<u64, NoSchema> {
        let members = self.checker.ty(t).types().to_vec();
        let mut size: u64 = 0;
        let mut count: usize = 0;
        for member in members {
            let flags = self.checker.ty(member).flags;
            // (Nor of a symbol, which `keyof number[]` has among its names
            // and the lowered union has not.)
            if flags.intersects(TypeFlags::UNDEFINED | TypeFlags::VOID | TypeFlags::ES_SYMBOL_LIKE)
            {
                continue;
            }
            count = count.saturating_add(1);
            size = size
                .saturating_add(self.json_schema_size(member, walk)?)
                .saturating_add(1);
        }
        match count {
            0 => Err(walk.none(
                "an `undefined`, which JSON has no form of",
                "use `null`, or an optional property",
            )),
            1 => Ok(size.saturating_sub(1)),
            _ => Ok(size.saturating_add(text_size(r#"{"anyOf":[]}"#))),
        }
    }

    /// [`Self::json_schema_size`] of an intersection: of object types, the
    /// object of all their members; of a brand (`string & { __brand: "Id"
    /// }`), its primitive's.
    fn intersection_schema_size(
        &mut self,
        t: TypeId,
        walk: &mut SchemaWalk,
    ) -> Result<u64, NoSchema> {
        let members = self.checker.ty(t).types().to_vec();
        for member in &members {
            let flags = self.checker.ty(*member).flags;
            if flags.intersects(TypeFlags::INSTANTIABLE) {
                return Err(walk.of_a_type_parameter());
            }
            if self.checker.is_array_or_tuple_type(*member) {
                return Err(walk.none(
                    "an array with members of its own, which JSON has no form of",
                    "use an object of the array and the members",
                ));
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return self.json_schema_size(*member, walk);
            }
        }
        self.object_schema_size(t, walk)
    }

    /// [`Self::json_schema_size`] of an object type, or of an intersection
    /// of them.
    fn object_schema_size(&mut self, t: TypeId, walk: &mut SchemaWalk) -> Result<u64, NoSchema> {
        if self.checker.is_array_type(t) {
            let element = self.checker.get_type_arguments(t).first().copied();
            let Some(element) = element else {
                // (A defence: an array has its element's type.)
                return Err(walk.of_a_type_parameter());
            };
            return walk.within("[]", |walk| {
                Ok(self
                    .json_schema_size(element, walk)?
                    .saturating_add(text_size(r#"{"items":,"type":"array"}"#)))
            });
        }
        if self.checker.is_tuple_type(t) {
            return self.tuple_schema_size(t, walk);
        }
        if self.checker.is_generic_mapped_type(t) {
            return Err(walk.of_a_type_parameter());
        }
        let symbol = self.checker.ty(t).symbol;
        if !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
        {
            return Err(walk.none(
                "a class, whose instances JSON has no form of",
                "write an interface of its fields",
            ));
        }
        for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
            if !self.checker.get_signatures_of_type(t, kind).is_empty() {
                return Err(walk.none("a function, which JSON has no form of", DATA));
            }
        }
        // `{"additionalProperties":false,"properties":{},"required":[],
        // "type":"object"}`, then each member's name (twice where it is
        // required), quotes and commas.
        let mut size = text_size(
            r#"{"additionalProperties":false,"properties":{},"required":[],"type":"object"}"#,
        );
        let properties = self.checker.get_properties_of_type(t);
        let is_the_runtimes = !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::INTERFACE)
            && self
                .checker
                .sym(symbol)
                .declarations
                .first()
                .is_some_and(|declaration| self.library_file(*declaration).is_some());
        if is_the_runtimes
            && properties.iter().any(|property| {
                self.checker
                    .sym(*property)
                    .flags
                    .intersects(SymbolFlags::METHOD)
            })
        {
            return Err(walk.none(
                "a value of the runtime's own, which JSON has no form of",
                "use a `string` for bytes or a time, an array for a collection",
            ));
        }
        for property in properties.iter() {
            let data = self.checker.sym(*property);
            let (flags, name) = (
                data.flags,
                crate::sources::literal_text(self.ast.names.text(&data.name)),
            );
            let value = self.checker.get_type_of_symbol(*property);
            let step = if walk.path.is_empty() {
                name.clone()
            } else {
                format!(".{name}")
            };
            size =
                size.saturating_add(walk.within(&step, |walk| self.json_schema_size(value, walk))?);
            let written = json_string_size(&name).saturating_add(2);
            size = size.saturating_add(written);
            if !flags.intersects(SymbolFlags::OPTIONAL) {
                size = size.saturating_add(written);
            }
        }
        let signatures = self.checker.get_index_infos_of_type(t);
        for signature in signatures.iter() {
            let info = self.checker.index_info(*signature);
            let (key, value) = (info.key_type, info.value_type);
            if self.is_number_domain(key) {
                return Err(walk.none(
                    "a record of number keys, which no pattern of a schema tells",
                    "use a `Record<string, V>`",
                ));
            }
            let step = if walk.path.is_empty() {
                "[key]"
            } else {
                ".[key]"
            };
            size =
                size.saturating_add(walk.within(step, |walk| self.json_schema_size(value, walk))?);
            if self
                .checker
                .ty(key)
                .flags
                .intersects(TypeFlags::TEMPLATE_LITERAL)
            {
                size = size.saturating_add(self.template_schema_size(key, walk)?);
            }
        }
        Ok(size)
    }

    /// [`Self::json_schema_size`] of a tuple type.
    fn tuple_schema_size(&mut self, t: TypeId, walk: &mut SchemaWalk) -> Result<u64, NoSchema> {
        let target = match &self.checker.ty(t).data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => t,
        };
        let TypeData::Tuple(tuple) = &self.checker.ty(target).data else {
            return Err(walk.of_a_type_parameter());
        };
        let kinds: Vec<ElementFlags> = tuple.element_infos.iter().map(|info| info.flags).collect();
        let elements = self.checker.get_type_arguments(t);
        let mut size =
            text_size(r#"{"items":false,"maxItems":,"minItems":,"prefixItems":[],"type":"array"}"#)
                .saturating_add(16);
        let mut rest = false;
        for (index, (kind, element)) in kinds.iter().zip(elements.iter()).enumerate() {
            if kind.intersects(ElementFlags::VARIADIC) {
                return Err(walk.of_a_type_parameter());
            }
            if rest {
                // (A defence: such a tuple has no lowered form yet.)
                return Err(walk.none(
                    "a tuple of elements after its rest, which a schema has no form of",
                    "write the rest last",
                ));
            }
            rest = kind.intersects(ElementFlags::REST);
            let step = format!("[{index}]");
            size = size
                .saturating_add(walk.within(&step, |walk| self.json_schema_size(*element, walk))?)
                .saturating_add(1);
        }
        Ok(size)
    }
}

/// The walk of a type for its JSON Schema.
#[derive(Default)]
struct SchemaWalk {
    /// The steps from the type to the part the walk is at.
    path: Vec<String>,
    /// The types the walk is within: one met again holds itself.
    open: FxHashSet<TypeId>,
    /// The bytes of the schema of each type walked.
    sizes: FxHashMap<TypeId, u64>,
}

impl SchemaWalk {
    /// What `walk` gives with `step` on the path; the path is kept where it
    /// finds a part of no schema.
    fn within(
        &mut self,
        step: &str,
        walk: impl FnOnce(&mut Self) -> Result<u64, NoSchema>,
    ) -> Result<u64, NoSchema> {
        self.path.push(step.to_string());
        let size = walk(self)?;
        self.path.pop();
        Ok(size)
    }

    fn none(&self, why: &str, repair: &'static str) -> NoSchema {
        NoSchema {
            path: self.path.concat(),
            why: why.to_string(),
            repair,
        }
    }

    fn of_a_type_parameter(&self) -> NoSchema {
        self.none(
            "built from a type parameter, whose schema only the caller knows",
            "pass the type parameter itself and let the caller name the whole type",
        )
    }
}

/// The bytes of `text`.
fn text_size(text: &str) -> u64 {
    u64::try_from(text.len()).unwrap_or(u64::MAX)
}

/// The bytes of `text` as a JSON string.
fn json_string_size(text: &str) -> u64 {
    text.chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            '\0'..='\u{1f}' => 6,
            _ => u64::try_from(c.len_utf8()).unwrap_or(4),
        })
        .fold(2, u64::saturating_add)
}

/// The bytes of a literal type's value in JSON.
fn literal_size(value: &LiteralValue) -> u64 {
    match value {
        LiteralValue::String(text) => json_string_size(&crate::sources::literal_text(text)),
        // (As the runtime writes it, with `serde_json`.)
        LiteralValue::Number(number) => text_size(&serde_json::Value::from(number.0).to_string()),
        LiteralValue::Bool(_) => text_size("false"),
        // (A `bigint` has no schema: a defence.)
        LiteralValue::PseudoBigInt(_) => 0,
    }
}
