//! The internal file (D-009, D-105): what the pin's checker needs in the
//! global scope that the runtime's declarations do not hold, and what
//! upstream's checker knows of the prelude's types without a declaration.
//! Each item names its source at the contract pin.
//!
//! Checker-only names ([`CHECKER_ONLY`], the checker's own `globalThis`,
//! and every name the renderer makes, which starts with
//! `names::RESERVED_PREFIX`) exist for the checker: user code that names
//! one gets STC0027 (`unavailable`, row `absent-globals`).

use std::collections::BTreeMap;

use submilli_tsc_contract::{
    GenericParameters, MangledName, MethodSig, PackageDeclaration, PropertySig, Type, TypeKind,
    TypeSymbol,
};

use super::names;
use super::render::{
    Context, FileIndex, Position, READONLY_VIEWS, Renderer, generic_list, global_prelude_types,
    is_checker_typed, is_view_alias,
};
use submilli_tsc_contract::compiler_error::CompilerFailure;

/// The names user code cannot name (STC0027), besides placeholders.
pub(crate) const CHECKER_ONLY: [&str; 11] = [
    "Function",
    "CallableFunction",
    "NewableFunction",
    "IArguments",
    "Symbol",
    "SymbolConstructor",
    "globalThis",
    "FlatArray",
    "FlatDepth",
    "TemplateStringsArray",
    "ImportMeta",
];

/// The values the internal file declares for upstream's intrinsics.
const INTRINSIC_VALUES: [&str; 2] = ["JSON", "assert"];

/// Whether a caller's prelude or host package may not declare `name` in
/// the global scope: a name the pin's checker gives its own meaning
/// ([`CHECKER_ONLY`]: a function's apparent type, the iteration protocol's
/// `Symbol`) or an intrinsic the internal file declares (D-117). The
/// runtime's declarations hold none of them.
pub(super) fn is_checkers_name(name: &str) -> bool {
    CHECKER_ONLY.contains(&name) || INTRINSIC_VALUES.contains(&name)
}

/// The start of a placeholder's name; its number follows. Every name the
/// renderer makes starts with `names::RESERVED_PREFIX`, which user code
/// cannot use for the library's declarations either (STC0027).
pub(crate) const PLACEHOLDER_PREFIX: &str = "__submilli_unresolved_";

/// The fixed part.
const FIXED: &str = r#"// The pin's required global types (checker.go `initializeChecker`):
// `Function` with the one member upstream gives a function value,
// `length` (infer/expr.rs, "A function's `length`"), and a member only a
// function has, so that no other value with a `length` is a `Function`
// (the pin calls such a value untyped, `isUntypedFunctionCall`, which
// upstream rejects: "cannot call value of type"); the strict function
// types and `arguments`' type, empty; and those the prelude declares,
// empty, in case a caller's prelude does not.
declare const __submilli_function: unique symbol;
// The key of the member that stands for an index signature TypeScript takes
// for no index (render.rs `index_member`).
declare const __submilli_index: unique symbol;
interface Function { readonly length: number; readonly [__submilli_function]: never; }
interface Object {}
interface Number {}
interface Boolean {}
interface RegExp {}
interface CallableFunction extends Function {}
interface NewableFunction extends Function {}
interface IArguments {}
// The well-known symbol the pin iterates through (`getIterationTypesOfIterable`).
interface Symbol {}
interface SymbolConstructor { readonly iterator: unique symbol; }
declare var Symbol: SymbolConstructor;
// Arrays iterate and index by number (stmt.rs `classify_for_of_source`,
// the `Array` arm); a string's elements are strings, a byte array's numbers.
interface String { readonly [n: number]: string; }
interface Uint8Array { [n: number]: number; }
// A regex match is an array of `string | undefined` (types.rs
// `is_regexp_match_array`, `Type::regexp_element`), which iteration, spread
// and the array methods see; an index read of one is `string`, a group that
// did not take part a missing value (expr.rs `numeric_key_element`,
// `index_read_may_miss`; row `missing-value`); upstream rejects an index
// write ("cannot assign to index of `RegExpMatchArray`", stmt.rs; row
// `match-array-write`).
interface RegExpMatchArray extends Array<string | undefined> { readonly [n: number]: string; }
interface RegExpExecArray extends Array<string | undefined> { readonly [n: number]: string; }
// The intrinsics (typed_ast.rs `Intrinsic::params` and `ret`; the replacer
// and space of `infer_json_stringify_call`).
declare const JSON: {
    readonly parse: (text: string) => unknown;
    readonly stringify: (value: unknown, replacer?: null | undefined, space?: number | string | null | undefined) => string;
};
declare function assert(condition: boolean, message?: string): void;
interface BigIntConstructor { fromString(value: string): bigint; }
// `flat` un-nests a literal depth of array levels (`array_flat_return_type`:
// "`flat`'s depth must be a non-negative integer literal"), as TypeScript's
// own `FlatArray` computes it; the depths TypeScript's type can count.
type FlatDepth = 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20;
type FlatArray<Arr, Depth extends number> = {
    done: Arr;
    recur: Arr extends ReadonlyArray<infer InnerArr>
        ? FlatArray<InnerArr, [-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20][Depth]>
        : Arr;
}[Depth extends -1 ? "done" : "recur"];
// Global types the pin's checker loads by name for constructs it checks:
// `TemplateStringsArray` for a tagged template, `ImportMeta` for
// `import.meta`; as TypeScript's library declares them. Upstream knows
// neither ("unknown type").
interface TemplateStringsArray extends ReadonlyArray<string> { readonly raw: readonly string[]; }
interface ImportMeta {}
"#;

/// The utility types, as TypeScript's library declares them, by name:
/// `Record`, which upstream resolves itself (resolve_type.rs
/// `resolve_record`), and the type operators the operator allows without a
/// feature wherever they are sound (`docs/divergences.md` §3, O-51; D-111).
/// The pin's checker also loads `Extract` for a `for-in` key over a generic
/// object and `Omit` (with `Pick` and `Exclude`) for a generic object rest.
/// Upstream's prelude declares the others ([`UPSTREAM_UTILITIES`]) as
/// aliases whose bodies apply themselves (`runtime/prelude/utility_types.rs`),
/// which its checker evaluates in Rust (`typechecker/infer/utility_types.rs`);
/// such an alias is written as this text, in its place ([`is_utility_alias`],
/// D-111, D-127). A name the prelude declares otherwise is the prelude's.
const UTILITY_TYPES: [(&str, &str); 16] = [
    (
        "Record",
        "type Record<K extends keyof any, T> = { [P in K]: T };\n",
    ),
    ("Partial", "type Partial<T> = { [P in keyof T]?: T[P] };\n"),
    (
        "Required",
        "type Required<T> = { [P in keyof T]-?: T[P] };\n",
    ),
    (
        "Readonly",
        "type Readonly<T> = { readonly [P in keyof T]: T[P] };\n",
    ),
    (
        "Pick",
        "type Pick<T, K extends keyof T> = { [P in K]: T[P] };\n",
    ),
    ("Exclude", "type Exclude<T, U> = T extends U ? never : T;\n"),
    ("Extract", "type Extract<T, U> = T extends U ? T : never;\n"),
    (
        "Omit",
        "type Omit<T, K extends keyof any> = Pick<T, Exclude<keyof T, K>>;\n",
    ),
    ("NonNullable", "type NonNullable<T> = T & {};\n"),
    (
        "Parameters",
        "type Parameters<T extends (...args: any) => any> = T extends (...args: infer P) => any ? P : never;\n",
    ),
    (
        "ReturnType",
        "type ReturnType<T extends (...args: any) => any> = T extends (...args: any) => infer R ? R : any;\n",
    ),
    (
        "Uppercase",
        "type Uppercase<S extends string> = intrinsic;\n",
    ),
    (
        "Lowercase",
        "type Lowercase<S extends string> = intrinsic;\n",
    ),
    (
        "Capitalize",
        "type Capitalize<S extends string> = intrinsic;\n",
    ),
    (
        "Uncapitalize",
        "type Uncapitalize<S extends string> = intrinsic;\n",
    ),
    ("NoInfer", "type NoInfer<T> = intrinsic;\n"),
];

/// The utility types upstream's checker evaluates itself, by the identity of
/// their prelude aliases (`utility_types::Utility::ALL`, `utility`), with the
/// number of type parameters TypeScript's text of each declares.
const UPSTREAM_UTILITIES: [(&str, usize); 15] = [
    ("Partial", 1),
    ("Required", 1),
    ("Readonly", 1),
    ("Pick", 2),
    ("Omit", 2),
    ("Exclude", 2),
    ("Extract", 2),
    ("NonNullable", 1),
    ("Parameters", 1),
    ("ReturnType", 1),
    ("NoInfer", 1),
    ("Uppercase", 1),
    ("Lowercase", 1),
    ("Capitalize", 1),
    ("Uncapitalize", 1),
];

/// Whether `symbol` is one of upstream's utility types by its mangled name
/// (`utility_types::utility`), whatever it declares: a global that module
/// scope shadows, which blocks no import of its name (`type_namespace.rs`
/// `blocking_type`).
pub(super) fn is_upstream_utility(symbol: &TypeSymbol) -> bool {
    UPSTREAM_UTILITIES
        .iter()
        .any(|&(name, _)| symbol.mangled_name == submilli_tsc_contract::mangle::prelude(name))
}

/// Whether the prelude's `key` is one of upstream's utility types
/// ([`UPSTREAM_UTILITIES`]): an alias of the prelude's identity for that
/// name (upstream matches `submilli:prelude#Partial`, never a body), with
/// the type parameters TypeScript's text declares. The internal file writes
/// it as that text, recorded as the prelude's entry, and a reference to it
/// names that declaration; the prelude's own body, an application of
/// itself, would be circular for TypeScript.
pub(super) fn is_utility_alias(key: &str, symbol: &TypeSymbol) -> bool {
    UPSTREAM_UTILITIES.iter().any(|&(name, arity)| {
        name == key
            && symbol.mangled_name == submilli_tsc_contract::mangle::prelude(name)
            && matches!(&symbol.kind, TypeKind::Alias { generics, .. } if generics.len() == arity)
    })
}

/// What arrays have beyond the prelude's `Array` declaration, of the
/// element type `ELEMENT` (the prelude's own type parameter, as the merged
/// declaration must name it): indexed by number and iterable
/// (`classify_for_of_source`, the `Array` arm; [`ARRAY_ITERATOR`]); `flat` un-nesting a literal
/// depth of array levels (`array_flat_return_type`: "`flat`'s depth must be
/// a non-negative integer literal") as TypeScript's `FlatArray` computes it,
/// over the depths it counts; and overloads, before the prelude's
/// signatures, narrowing `filter`'s, `find`'s and `findLast`'s result by a
/// callback's type predicate (`narrow_by_callback_predicate`). The
/// overloads' own parameters take reserved names and every reference is
/// qualified, so no type parameter of the prelude's captures one.
const ARRAY_MEMBERS: &str = "flat<__submilli_a, __submilli_d extends globalThis.FlatDepth = 1>(this: __submilli_a, depth?: __submilli_d): globalThis.FlatArray<__submilli_a, __submilli_d>[];
filter<__submilli_s extends ELEMENT>(predicate: (value: ELEMENT, index: number, array: ELEMENT[]) => value is __submilli_s): __submilli_s[];
find<__submilli_s extends ELEMENT>(predicate: (value: ELEMENT, index: number, array: ELEMENT[]) => value is __submilli_s): __submilli_s | undefined;
findLast<__submilli_s extends ELEMENT>(predicate: (value: ELEMENT, index: number, array: ELEMENT[]) => value is __submilli_s): __submilli_s | undefined;
";

/// `every` narrowing the array by a callback's type predicate
/// (`every_guard_envs`, predicate_envs.rs), of the element type `ELEMENT`:
/// for an array, and for a read-only one, which stays read-only.
const ARRAY_EVERY: &str = "every<__submilli_s extends ELEMENT>(predicate: (value: ELEMENT, index: number, array: ELEMENT[]) => value is __submilli_s): this is __submilli_s[];\n";
const READONLY_ARRAY_EVERY: &str = "every<__submilli_s extends ELEMENT>(predicate: (value: ELEMENT, index: number, array: ELEMENT[]) => value is __submilli_s): this is readonly __submilli_s[];\n";

/// An array's iteration, of the element type `ELEMENT`, where the prelude
/// declares the `Iterator` it names (`iterates`).
const ARRAY_ITERATOR: &str = "[Symbol.iterator](): globalThis.Iterator<ELEMENT>;\n";

/// Whether the prelude declares `Iterator` as an interface of one type
/// parameter, which every `[Symbol.iterator]` member the internal file
/// writes names; without it no built-in receiver iterates (a rejection,
/// where a reference that does not resolve would iterate as `any`).
fn iterates(prelude: &PackageDeclaration) -> bool {
    matches!(
        prelude.types.get("Iterator").map(|symbol| &symbol.kind),
        Some(TypeKind::Interface { generics, .. }) if generics.len() == 1
    )
}

/// The overload narrowing `Set#intersection` to a narrower argument set
/// (`narrow_set_intersection`), of the element type `ELEMENT`.
const SET_MEMBERS: &str = "intersection<__submilli_u extends ELEMENT>(other: globalThis.ReadonlySet<__submilli_u>): globalThis.Set<__submilli_u>;\n";

/// `members` of the element type `element`.
fn of_element(members: &str, element: &str) -> String {
    members.replace("ELEMENT", element)
}

/// The one type parameter of the prelude's `collection`, declarable.
fn element_of(prelude: &PackageDeclaration, collection: &str) -> Option<String> {
    match prelude.types.get(collection).map(|symbol| &symbol.kind) {
        Some(TypeKind::Interface { generics, .. }) => match generics.names.as_slice() {
            [element] => Some(names::binding(element)),
            _ => None,
        },
        _ => None,
    }
}

/// The internal file of a compile whose prelude is `prelude`, with the
/// placeholders the other files named.
pub(crate) fn render<'d>(
    renderer: &mut Renderer<'d>,
    file: FileIndex,
    prelude: &'d PackageDeclaration,
) -> Result<String, CompilerFailure> {
    let ctx = Context::global(file);
    let iterates = iterates(prelude);
    let mut out = String::from(FIXED);
    for (name, declaration) in UTILITY_TYPES {
        match prelude.types.get(name) {
            None => out.push_str(declaration),
            Some(symbol) if is_utility_alias(name, symbol) => {
                out.push_str(declaration);
                renderer.record(file, vec![name.to_string()], &prelude.package_name, symbol)?;
            }
            Some(_) => {}
        }
    }
    renderer.render_module_namespaces(&mut out, file)?;
    renderer.render_hidden(&mut out, file)?;
    renderer.render_module_aliases(&mut out, file)?;
    if let Some(element) = element_of(prelude, "Array") {
        out.push_str("interface Array<");
        out.push_str(&element);
        out.push_str("> {\n[n: number]: ");
        out.push_str(&element);
        out.push_str(";\n");
        if iterates {
            out.push_str(&of_element(ARRAY_ITERATOR, &element));
        }
        out.push_str(&of_element(ARRAY_MEMBERS, &element));
        out.push_str(&of_element(ARRAY_EVERY, &element));
        out.push_str("}\n");
        renderer.within_budget(out.len())?;
    } else if !prelude.types.contains_key("Array") {
        // The pin requires a global `Array` of one type parameter
        // (`initializeChecker`), as it requires those above; a prelude
        // without one gets an empty one.
        out.push_str("interface Array<T> {}\n");
    }
    if let Some(element) = element_of(prelude, "Set") {
        out.push_str("interface Set<");
        out.push_str(&element);
        out.push_str("> {\n");
        out.push_str(&of_element(SET_MEMBERS, &element));
        out.push_str("}\n");
        renderer.within_budget(out.len())?;
    }
    constructor_statics(renderer, &mut out, prelude, &ctx)?;
    if iterates {
        iterables(renderer, &mut out, prelude, &ctx)?;
    }
    for (collection, view, excluded) in READONLY_VIEWS {
        let spec = View {
            collection,
            view,
            excluded,
            iterates,
        };
        readonly_view(renderer, &mut out, prelude, &spec, &ctx)?;
    }
    for (key, symbol) in &prelude.types {
        if renderer.is_declared_view_alias(key, symbol) {
            renderer.record(file, vec![key.clone()], &prelude.package_name, symbol)?;
        }
    }
    // Last: every other file, and this one, has named its parent classes.
    renderer.parent_declarations(&mut out);
    Ok(out)
}

/// The constructors' statics that upstream types itself, as overloads before
/// the prelude's signatures: `Array.from` without a mapper keeping the
/// source's element type (generic.rs, "The no-mapper form preserves the
/// source type"), the prelude's own source parameter kept, only where the
/// prelude declares it. `Object.assign`, `values` and `entries`, which
/// upstream types by its own shapes (`object_assign_result`,
/// `enumerated_values`), keep the prelude's signatures: TypeScript's
/// intersections and implicit index signatures would accept what upstream
/// rejects (array targets, primitive sources, optional fields; D-120).
fn constructor_statics(
    renderer: &mut Renderer<'_>,
    out: &mut String,
    prelude: &PackageDeclaration,
    ctx: &Context,
) -> Result<(), CompilerFailure> {
    if let Some(TypeKind::Interface { methods, .. }) = prelude
        .types
        .get("ArrayConstructor")
        .map(|symbol| &symbol.kind)
        && let Some(from) = methods.get("from")
        && let (Some(element), Some(source)) = (from.generics.first(), from.params.first())
    {
        let sig = MethodSig {
            optional: false,
            // The element's bound, if the prelude gives it one, with it.
            generics: GenericParameters {
                names: vec![element.clone()],
                constraints: Box::new(
                    from.generics
                        .constraints
                        .get(element)
                        .map(|bound| (element.clone(), bound.clone()))
                        .into_iter()
                        .collect(),
                ),
            },
            params: vec![source.clone()],
            ret: Type::Array(Box::new(Type::TypeVar(element.clone()))),
            predicate: None,
            doc: None,
        };
        out.push_str("interface ArrayConstructor {\n");
        renderer.method_of(out, "from", &sig, ctx)?;
        out.push_str("}\n");
    }
    if is_array_predicate(prelude) {
        out.push_str(ARRAY_CONSTRUCTOR_IS_ARRAY);
    }
    renderer.within_budget(out.len())
}

/// `Array.isArray` narrowing to the array members of its argument's type,
/// of either mutability, and to a mutable array otherwise, as upstream
/// narrows (`readonly/readonly_array_reads.ts`): the prelude's `value is
/// unknown[]` makes a `readonly number[]` member an intersection with
/// `unknown[]`. The predicate's type is not assignable to the parameter's,
/// which TypeScript reports in a library file that is not checked, as it
/// reports the prelude's own. An overload before the prelude's, with
/// reserved names and qualified references.
const ARRAY_CONSTRUCTOR_IS_ARRAY: &str = "interface ArrayConstructor {
isArray<__submilli_t>(value: __submilli_t): value is __submilli_t extends readonly unknown[] ? __submilli_t : unknown[];
}
";

/// Whether the prelude declares `ArrayConstructor.isArray` as it does at the
/// pin: `isArray<T>(value: T): value is unknown[]`, which the overload
/// above stands in front of. (A generic `ArrayConstructor` is an unresolved
/// reference to the checker, a placeholder, so its arity needs no guard.)
fn is_array_predicate(prelude: &PackageDeclaration) -> bool {
    let Some(TypeKind::Interface { methods, .. }) = prelude
        .types
        .get("ArrayConstructor")
        .map(|symbol| &symbol.kind)
    else {
        return false;
    };
    let Some(is_array) = methods.get("isArray") else {
        return false;
    };
    matches!(is_array.generics.names.as_slice(), [only] if matches!(
        is_array.params.as_slice(),
        [param] if param.ty == Type::TypeVar(only.clone()) && !param.optional && !param.rest
    )) && matches!(
        &is_array.predicate,
        Some(predicate) if predicate.parameter_index == 0
            && predicate.asserted_type == Type::Array(Box::new(Type::Unknown))
    )
}

/// The placeholders, after every other file is rendered: classes of a
/// private member, which no value but their own is assignable to, as
/// upstream relates nothing to an unresolved reference
/// (`assignable.rs`, `interface_full_form`); the member holds the type
/// arguments, so that two instances relate as their arguments do, as
/// upstream's covariant fallback relates them.
pub(crate) fn placeholders(out: &mut String, placeholders: &[(&str, usize)]) {
    for (name, arity) in placeholders {
        out.push_str("declare class ");
        out.push_str(name);
        if *arity > 0 {
            out.push('<');
            for index in 0..*arity {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push('T');
                out.push_str(&index.to_string());
            }
            out.push('>');
        }
        out.push_str(" { private readonly ");
        out.push_str(name);
        out.push_str(": ");
        if *arity == 0 {
            out.push_str("never");
        } else {
            out.push('[');
            for index in 0..*arity {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push('T');
                out.push_str(&index.to_string());
            }
            out.push(']');
        }
        out.push_str("; }\n");
    }
}

/// `sig` with each callback's parameter of the collection's own type read
/// only, as upstream gives a read-only receiver's callbacks
/// (`readonly_callback_receivers`, lookup.rs): `ReadonlyMap#forEach`'s
/// callback receives a `ReadonlyMap`.
fn readonly_callback_receivers(sig: &MethodSig, own: &MangledName) -> MethodSig {
    let mut sig = sig.clone();
    for param in &mut sig.params {
        if let Type::Function { params, .. } = &mut param.ty {
            for callback_param in params {
                if matches!(callback_param, Type::InterfaceRef { mangled, .. } if mangled == own) {
                    *callback_param = Type::Readonly(Box::new(callback_param.clone()));
                }
            }
        }
    }
    sig
}

/// `U` of an `iterator(): Iterator<U>` method, the structural protocol
/// upstream iterates by (`classify_for_of_source`).
fn iterated_element(iterator: &MethodSig) -> Option<&Type> {
    if !iterator.params.is_empty() || !iterator.generics.is_empty() {
        return None;
    }
    match &iterator.ret {
        Type::InterfaceRef { mangled, args, .. }
            if *mangled == submilli_tsc_contract::mangle::prelude("Iterator")
                && args.len() == 1 =>
        {
            args.first()
        }
        _ => None,
    }
}

/// The prelude's built-in receivers that iterate: an interface of direct
/// dispatch (a runtime type, not a protocol user code implements) whose
/// `iterator()` returns `Iterator<U>` iterates as `U` (`classify_for_of_source`,
/// the structural arm). A protocol interface (`Iterable`, `Iterator`) gets
/// no member, as user classes implement it without one; iterating it is row
/// `named-iterator-protocol` (PRF-009).
fn iterables(
    renderer: &mut Renderer<'_>,
    out: &mut String,
    prelude: &PackageDeclaration,
    ctx: &Context,
) -> Result<(), CompilerFailure> {
    for (name, symbol) in global_prelude_types(prelude) {
        let TypeKind::Interface {
            generics,
            methods,
            dispatch: submilli_tsc_contract::Dispatch::Direct,
            ..
        } = &symbol.kind
        else {
            continue;
        };
        let Some(element) = methods.get("iterator").and_then(iterated_element) else {
            continue;
        };
        // An augmentation without the bounds merges with the bounded
        // declaration (`areTypeParametersIdentical`).
        out.push_str("interface ");
        out.push_str(name);
        generic_list(out, generics);
        out.push_str(" { [Symbol.iterator](): globalThis.Iterator<");
        let depth = renderer.enter_generics(generics);
        let rendered = renderer.ty(out, element, ctx, Position::Top, 0);
        renderer.leave_generics(depth);
        rendered?;
        out.push_str(">; }\n");
    }
    Ok(())
}

/// The read-only view `view` of the prelude's `collection`: its members
/// without the `excluded` ones upstream rejects on a read-only receiver,
/// its properties read-only, iterated as the collection is. `ReadonlyArray`
/// is what `readonly T[]` names (types.rs `Type::Readonly`, "also spelled
/// `ReadonlyArray<T>`"), read by index as an array; `ReadonlyMap` and
/// `ReadonlySet` stand for the prelude's aliases of those names
/// (`type ReadonlyMap<K, V> = readonly Map<K, V>`).
fn readonly_view(
    renderer: &mut Renderer<'_>,
    out: &mut String,
    prelude: &PackageDeclaration,
    spec: &View<'_>,
    ctx: &Context,
) -> Result<(), CompilerFailure> {
    let View {
        collection,
        view,
        excluded,
        iterates,
    } = *spec;
    let Some(TypeKind::Interface {
        generics,
        methods,
        properties,
        ..
    }) = prelude.types.get(collection).map(|symbol| &symbol.kind)
    else {
        return Ok(());
    };
    // A view is an interface of its own: the collection's bounds are its.
    out.push_str("interface ");
    out.push_str(view);
    let element = generics
        .first()
        .map_or_else(|| "unknown".to_string(), |name| names::binding(name));
    let depth = renderer.enter_generics(generics);
    let rendered = renderer.type_parameters(out, generics, ctx).and_then(|()| {
        out.push_str(" {\n");
        readonly_members(
            renderer,
            out,
            &element,
            collection,
            ViewParts {
                methods,
                properties,
                excluded,
                iterates,
            },
            ctx,
        )
    });
    renderer.leave_generics(depth);
    rendered?;
    out.push_str("}\n");
    Ok(())
}

/// The members of a read-only view, its type parameters in scope.
fn readonly_members(
    renderer: &mut Renderer<'_>,
    out: &mut String,
    element: &str,
    collection: &str,
    parts: ViewParts<'_>,
    ctx: &Context,
) -> Result<(), CompilerFailure> {
    let ViewParts {
        methods,
        properties,
        excluded,
        iterates,
    } = parts;
    if collection == "Array" {
        out.push_str("readonly [n: number]: ");
        out.push_str(element);
        out.push_str(";\n");
        if iterates {
            out.push_str(&of_element(ARRAY_ITERATOR, element));
        }
        out.push_str(&of_element(ARRAY_MEMBERS, element));
        out.push_str(&of_element(READONLY_ARRAY_EVERY, element));
        renderer.within_budget(out.len())?;
    } else if collection == "Set" {
        out.push_str(&of_element(SET_MEMBERS, element));
        renderer.within_budget(out.len())?;
    }
    if iterates
        && collection != "Array"
        && let Some(element) = methods.get("iterator").and_then(iterated_element)
    {
        out.push_str("[Symbol.iterator](): globalThis.Iterator<");
        renderer.ty(out, element, ctx, Position::Top, 0)?;
        out.push_str(">;\n");
    }
    for (name, sig) in properties {
        renderer.readonly_property(out, name, sig.optional, &sig.ty, ctx)?;
    }
    let own = submilli_tsc_contract::mangle::prelude(collection);
    for (name, sig) in methods {
        if !excluded.contains(&name.as_str()) && !is_checker_typed(collection, name) {
            renderer.method_of(out, name, &readonly_callback_receivers(sig, &own), ctx)?;
        }
    }
    Ok(())
}

/// What a read-only view takes of its collection.
struct ViewParts<'p> {
    methods: &'p BTreeMap<String, MethodSig>,
    properties: &'p BTreeMap<String, PropertySig>,
    excluded: &'p [&'p str],
    /// Whether the prelude's `Iterator` lets the view iterate.
    iterates: bool,
}

/// A read-only view: the collection's local name in the prelude, the
/// view's name, the members it leaves out, and whether it iterates.
#[derive(Clone, Copy)]
struct View<'a> {
    collection: &'a str,
    view: &'a str,
    excluded: &'a [&'a str],
    iterates: bool,
}
