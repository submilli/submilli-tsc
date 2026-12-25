//! Programs with errors are lowered (INT-026, D-235): for each construct
//! the lowering takes (INT-004 to INT-006: declarations, calls, members,
//! literals, operators, conditions, narrowed reads), a script with an
//! error in it and one with an error around it. Each comes back as its
//! whole tree, which the validator accepted, with the checker's
//! diagnostics unchanged and none of the lowering's: the same diagnostics
//! as `submilli-tsc check`, which runs the checker alone (I-052), with the
//! pin's codes. What the checker typed through its error recovery is a
//! placeholder of the tree, `null` typed `Type::Error`.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{check_script, placeholders, runtime_note};
use submilli_front_end::typed_ast::TypedStmtKind;
use submilli_front_end::{Diagnostic, FileId, Severity, Span};

const FILE: FileId = FileId(0);

/// One diagnostic as the command line and the API both give it: the
/// severity, the range in the script, the message, the flattened chain
/// and help, and the related locations.
type Compared = (
    String,
    (u64, u64),
    String,
    Vec<String>,
    Vec<((u64, u64), String)>,
);

/// The scripts, each with an error: (name, source, the source texts the
/// placeholders stand at).
const CASES: &[(&str, &str, &[&str])] = &[
    // Declarations.
    (
        "global_rejected",
        "const g: number = \"a\";\nfunction main(): number {\n  return g;\n}\n",
        &["\"a\""],
    ),
    (
        "local_rejected",
        "function main(): number {\n  let x: number = \"a\";\n  const y = x + 1;\n  return y;\n}\n",
        &["\"a\""],
    ),
    (
        "local_around",
        "function main(): number {\n  const y: string = 1 + 2;\n  return 0;\n}\n",
        &["1 + 2"],
    ),
    (
        "unresolved_annotation",
        "function f(a: Nope): Nope {\n  return a;\n}\nfunction main(): number {\n  const x: Nope = f(1);\n  return 0;\n}\n",
        &[],
    ),
    (
        "returned_rejected",
        "function f(): number {\n  return \"a\";\n}\nfunction main(): number {\n  return f();\n}\n",
        &["\"a\""],
    ),
    (
        "missing_return",
        "function f(x: number): number {\n  if (x > 0) {\n    return 1;\n  }\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &[],
    ),
    (
        "assignment_rejected",
        "let g = 1;\nfunction main(): number {\n  let x = 1;\n  x = \"a\";\n  g = \"b\";\n  return x + g;\n}\n",
        &["\"a\"", "\"b\""],
    ),
    (
        "assignment_to_unresolved",
        "function main(): number {\n  missing = 1;\n  return 0;\n}\n",
        &[],
    ),
    (
        "interface_member_unresolved",
        "interface P {\n  x: number;\n  y: Nope;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "enum_member_missing",
        "enum E {\n  A,\n  B,\n}\nfunction main(): number {\n  const e: E = E.A;\n  return E.C;\n}\n",
        &["E.C"],
    ),
    (
        "redeclared",
        "let g = 1;\nlet g = 2;\nfunction f(): number {\n  return g;\n}\nfunction f(): number {\n  return 2;\n}\nfunction main(): number {\n  return f();\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "jump_outside_a_loop",
        "function main(): number {\n  break;\n  if (true) {\n    continue;\n  }\n  while (true) {\n    break nope;\n  }\n  return 0;\n}\nreturn 1;\n",
        &[],
    ),
    // Calls.
    (
        "call_argument_rejected",
        "function f(a: number): number {\n  return a;\n}\nfunction main(): number {\n  return f(\"x\");\n}\n",
        &["f(\"x\")"],
    ),
    (
        "call_too_many",
        "function f(a: number): number {\n  return a;\n}\nfunction main(): number {\n  const b: string = f(1, 2, 3);\n  return f(1, 2);\n}\n",
        &["f(1, 2, 3)", "f(1, 2)"],
    ),
    (
        "function_value_call_too_many",
        "function apply(f: (x: number) => number): number {\n  return f(1, 2, 3);\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["f(1, 2, 3)"],
    ),
    (
        "call_too_few",
        "function f(a: number, b: number): number {\n  return a + b;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &["f(1)"],
    ),
    (
        "call_around",
        "function f(a: number): number {\n  return a;\n}\nfunction main(): number {\n  const s: string = f(f(1));\n  return f(missing);\n}\n",
        &["f(f(1))", "missing"],
    ),
    (
        "call_failed_with_a_closure",
        "function g<T>(a: T, b: T, c: (t: T) => T): T {\n  return a;\n}\nfunction main(): number {\n  g(\"\", 3, (a) => a);\n  return 0;\n}\n",
        &["g(\"\", 3, (a) => a)"],
    ),
    (
        "call_unresolved",
        "function main(): number {\n  return nope(1) + 2;\n}\n",
        &["nope(1) + 2"],
    ),
    (
        "call_not_callable",
        "function main(): number {\n  const x = 1;\n  return x();\n}\n",
        &["x()"],
    ),
    (
        "call_of_global_scope",
        "function main(): number {\n  console.log(1, missing);\n  return Math.max(\"a\", 1);\n}\n",
        &["missing", "Math.max(\"a\", 1)"],
    ),
    (
        "generic_call_rejected",
        "function id<T extends number>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return id(\"a\");\n}\n",
        &["id(\"a\")"],
    ),
    (
        "function_value_call",
        "function twice(f: (x: number) => number, x: number): number {\n  return f(f(x));\n}\nfunction inc(x: number): number {\n  return x + 1;\n}\nfunction main(): number {\n  return twice(inc, \"a\");\n}\n",
        &["twice(inc, \"a\")"],
    ),
    // Members.
    (
        "member_missing",
        "function main(): number {\n  const s = \"abc\";\n  return s.nope;\n}\n",
        &["s.nope"],
    ),
    (
        "method_missing",
        "function main(): number {\n  const s = \"abc\";\n  return s.nope(1);\n}\n",
        &["s.nope(1)"],
    ),
    (
        "method_argument_rejected",
        "function main(): string {\n  const s = \"abc\";\n  return s.charAt(\"x\");\n}\n",
        &["s.charAt(\"x\")"],
    ),
    (
        "member_around",
        "function main(): number {\n  const s = \"abc\";\n  const n: string = s.length;\n  return missing.length;\n}\n",
        &["s.length", "missing.length"],
    ),
    // Structural values (INT-019).
    (
        "object_literal_property_rejected",
        "function main(): number {\n  const p: { x: number } = { x: \"a\" };\n  return 0;\n}\n",
        &[],
    ),
    (
        "object_literal_value_unresolved",
        "function main(): number {\n  const o = { a: missing, b: 1 };\n  return o.b;\n}\n",
        &["missing"],
    ),
    (
        "object_spread_unresolved",
        // TypeScript types a spread of its error type as `any`, so the
        // literal is the placeholder.
        "function main(): number {\n  const o = { ...nope, a: 1 };\n  return 0;\n}\n",
        &["{ ...nope, a: 1 }"],
    ),
    // Spreads of structural values (INT-032).
    (
        "union_spread_value_unresolved",
        "type A = { a: number };\ntype B = { b: string };\nfunction f(v: A | B): number {\n  const o = { ...v, c: missing };\n  return 0;\n}\nfunction main(): number {\n  return f({ a: 1 });\n}\n",
        &["missing"],
    ),
    (
        "union_spread_around",
        "type A = { a: number };\ntype B = { b: string };\nfunction f(v: A | B): number {\n  const o: number = { ...v };\n  return 0;\n}\nfunction main(): number {\n  return f({ a: 1 });\n}\n",
        &[],
    ),
    (
        "generic_spread_value_unresolved",
        "function f<T extends object>(t: T) {\n  return { ...t, x: missing };\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "mapped_spread_value_unresolved",
        "function f<T>(p: Partial<T>) {\n  return { ...p, x: missing };\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "generic_spread_around",
        "function f<T extends object>(t: T): number {\n  const o: number = { ...t };\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "interface_spread_around",
        "interface P {\n  a: number;\n}\nfunction f(p: P): string {\n  const o = { ...p };\n  return o.a;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    // TypeScript types the literal `any` (a spread of its error type), so
    // it is the placeholder; a read of `o.b` is I-177's (PRF-015).
    (
        "interface_spread_source_rejected",
        "interface P {\n  a: number;\n}\nfunction f(p: P): number {\n  const o = { b: 1, ...p.nope };\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["{ b: 1, ...p.nope }"],
    ),
    (
        "object_spread_member_missing",
        "function f(o: object): number {\n  const c = { ...o };\n  return c.nope;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "host_backed_spread_rejected",
        "import { stat } from \"submilli:fs\";\nfunction main(): number {\n  const c = { ...stat(1) };\n  return c.size;\n}\n",
        &[],
    ),
    (
        "computed_key_unresolved",
        "function main(): number {\n  const o = { [nope]: 1, b: 2 };\n  return 0;\n}\n",
        &["nope"],
    ),
    (
        "shorthand_with_a_default",
        "function main(): number {\n  const a = 1;\n  const o = { a = 2 };\n  return 0;\n}\n",
        &["{ a = 2 }"],
    ),
    (
        "array_spread_of_no_iterable",
        "function main(): number {\n  const xs = [0, ...5];\n  return xs.length;\n}\n",
        &[],
    ),
    (
        "write_target_left_out",
        "function f(): number {\n  return 1;\n}\nfunction f(): number {\n  ({ r: ({ get v() { return [1]; } }).v }).r.length = 0;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "element_key_searched",
        "function main(): number {\n  const v = nope[(({ get v() { return \"a\"; } }).v).length];\n  return 0;\n}\n",
        &["nope[(({ get v() { return \"a\"; } }).v).length]"],
    ),
    (
        "computed_key_searched",
        "function main(): number {\n  const n: number = { [({ get v() { return \"a\"; } }).v]: nope };\n  return 0;\n}\n",
        &["{ [({ get v() { return \"a\"; } }).v]: nope }"],
    ),
    (
        "array_spread_searched",
        "function main(): number {\n  const n: number = [...[({ get v() { return \"a\"; } }).v], nope];\n  return 0;\n}\n",
        &["[...[({ get v() { return \"a\"; } }).v], nope]"],
    ),
    (
        "field_write_unresolved",
        "function main(): number {\n  const o = { a: 1 };\n  o.b = 2;\n  const r: Record<\"a\", number> = { a: 1 };\n  r.b = 1;\n  return o.a;\n}\n",
        &[],
    ),
    (
        "element_write_of_a_string_index",
        "function main(): number {\n  const xs = [1];\n  const k: string = \"0\";\n  xs[k] = 2;\n  return 0;\n}\n",
        &[],
    ),
    (
        "proto_searched",
        "function main(): number {\n  const n: number = { __proto__: {}, b: nope };\n  return 0;\n}\n",
        &["{ __proto__: {}, b: nope }"],
    ),
    (
        "inherited_member_write_rejected",
        "function main(): number {\n  const o = { a: 1 };\n  o.toString = 5;\n  return 0;\n}\n",
        &[],
    ),
    (
        "array_element_rejected",
        "function main(): number {\n  const xs: number[] = [1, \"a\"];\n  return xs.length;\n}\n",
        &[],
    ),
    (
        "array_spread_unresolved",
        // An array of `any` elements, which the declaration takes.
        "function main(): number {\n  const xs = [0, ...nope];\n  return 0;\n}\n",
        &["const xs = [0, ...nope];"],
    ),
    (
        "field_missing",
        "function main(): number {\n  const p = { x: 1 };\n  return p.y;\n}\n",
        &["p.y"],
    ),
    (
        "field_write_rejected",
        "function main(): number {\n  const p = { x: 1 };\n  p.x = \"a\";\n  return p.x;\n}\n",
        &["\"a\""],
    ),
    (
        "element_write_unresolved",
        "function main(): number {\n  const xs = [1];\n  xs[nope] = 2;\n  return xs[0];\n}\n",
        &["nope"],
    ),
    (
        "element_of_a_record_around",
        "function main(): number {\n  const r: Record<string, number> = { a: 1 };\n  const s: string = r[\"a\"];\n  return r[missing];\n}\n",
        &["r[\"a\"]", "missing"],
    ),
    // Members and paths (INT-030).
    (
        "in_key_unresolved",
        "function main(): number {\n  const o = { a: 1 };\n  const b = nope in o;\n  return 0;\n}\n",
        &["nope"],
    ),
    (
        "in_object_rejected",
        "function main(): number {\n  const b = \"a\" in 5;\n  return 0;\n}\n",
        &["5"],
    ),
    (
        "new_argument_rejected",
        "function main(): number {\n  const e = new Error(5);\n  const u = new Uint8Array(\"a\");\n  return 0;\n}\n",
        &["new Error(5)", "new Uint8Array(\"a\")"],
    ),
    // Run-time keys (INT-031).
    (
        "held_key_receiver_unresolved",
        "const K = \"lastIndex\";\nfunction f(): number {\n  return nope[K];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["nope[K]"],
    ),
    (
        "held_key_value_rejected",
        "const K = \"lastIndex\";\nfunction f(r: RegExp): number {\n  r[K] = \"a\";\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["\"a\""],
    ),
    (
        "number_name_key_beside",
        "function f(xs: number[], k: `${number}`): number {\n  return xs[k] + nope;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["xs[k] + nope"],
    ),
    (
        "union_element_key_unresolved",
        "function f(x: string | string[]): string {\n  return x[nope];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["nope"],
    ),
    (
        "part_argument_rejected",
        "function f(x: number[] & { extra?: number }): number {\n  x.push(\"a\");\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["x.push(\"a\")"],
    ),
    (
        "generic_element_key_unresolved",
        "function get<O, K extends keyof O>(o: O, k: K): O[K] {\n  return o[nope];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["o[nope]"],
    ),
    (
        "generic_receiver_possibly_undefined",
        "function f<T extends Record<string, number> | undefined, K extends keyof T>(obj: T, key: K): unknown {\n  return obj[key];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["obj[key]"],
    ),
    (
        "generic_receiver_rejected",
        "function f<S extends Record<string, number> | undefined>(s: S, k: keyof S): void {\n  s[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["s[k]"],
    ),
    (
        "generic_receiver_after_its_error",
        "function f<T extends Record<keyof T, string> | undefined, K extends keyof T>(obj: T, key: K): number {\n  const x1 = obj[key];\n  const x2 = obj && obj[key];\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["obj[key]"],
    ),
    (
        "held_key_bound_value_rejected",
        "const K = \"lastIndex\";\nfunction g<T extends RegExp>(r: T): void {\n  r[K] = \"a\";\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["\"a\""],
    ),
    (
        "erroneous_receiver_of_a_part",
        "function g(a: number): number[] & { e?: number } {\n  return [a];\n}\nfunction f(i: number, k: `${number}`): number {\n  const a = g(\"x\").length;\n  const b = g(\"y\")[0];\n  const c = g(\"z\")[i];\n  g(\"w\")[k] = 1;\n  g(\"v\").push(1);\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\").length"],
    ),
    (
        "erroneous_receiver_held_for_its_key",
        "const L = \"length\";\nconst K = \"lastIndex\";\nfunction h(): number[] & { e?: number } {\n  return [1];\n}\nfunction f<T extends RegExp>(g: (a: number) => T): number {\n  g(\"x\")[K] = 1;\n  return h(5)[L] + g(\"y\")[K];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\")[K] = 1;", "h(5)[L]", "g(\"y\")[K]"],
    ),
    (
        "erroneous_receiver_of_a_union",
        "function g(a: number): number[] | string[] {\n  return [a];\n}\nfunction t(a: number): [number, string] | [string] {\n  return [\"s\"];\n}\nfunction f(k: `${number}`): unknown {\n  return [g(\"x\")[k], t(\"y\")[0]];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\")[k]", "t(\"y\")[0]"],
    ),
    (
        "erroneous_receiver_of_a_bound",
        "function f<T extends number[]>(g: (a: number) => T, i: number): number {\n  return g(\"x\").length + g(\"y\")[i];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\").length", "g(\"y\")[i]"],
    ),
    (
        "new_unresolved",
        "function main(): number {\n  const x = new Nope(1);\n  return 0;\n}\n",
        &["new Nope(1)"],
    ),
    (
        "narrowed_member_beside",
        "type O = { v: number | null };\nfunction f(o: O): number {\n  if (o.v !== null) {\n    const n: number = o.v;\n    return n + nope;\n  }\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["n + nope"],
    ),
    (
        "dispatched_argument_unresolved",
        "function f(x: string | string[]): number {\n  return x.indexOf(nope);\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["nope"],
    ),
    (
        "dispatched_argument_rejected",
        "function f(x: string | string[]): number {\n  return x.indexOf(5);\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["x.indexOf(5)"],
    ),
    (
        "dispatched_receiver_around",
        "function f(x: string | string[]): number {\n  const n: string = x.length;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["x.length"],
    ),
    (
        "field_call_argument_rejected",
        "function id(n: number): number {\n  return n;\n}\nfunction main(): number {\n  const o: { f: (n: number) => number } = { f: id };\n  return o.f(\"a\");\n}\n",
        &["o.f(\"a\")"],
    ),
    (
        "global_property_write_rejected",
        "function main(): number {\n  const xs = [1];\n  xs.length = \"a\";\n  const u = new Uint8Array(2);\n  u[0] = \"b\";\n  return 0;\n}\n",
        &["\"a\"", "\"b\""],
    ),
    // Literals.
    (
        "literal_rejected",
        "function main(): number {\n  const x: 1 = 2;\n  const t: true = false;\n  const s: \"a\" = \"b\";\n  return x;\n}\n",
        &["2", "false", "\"b\""],
    ),
    // Operators.
    (
        "operand_rejected",
        "function main(): number {\n  const s = \"abc\";\n  return s - 1;\n}\n",
        &["s - 1"],
    ),
    (
        "operand_after_a_call_kept_by_its_span",
        "function main(): number {\n  return Math.max(1, 2, 3) - \"a\";\n}\n",
        &["Math.max(1, 2, 3) - \"a\""],
    ),
    (
        "operator_around",
        "function main(): number {\n  const n = 1;\n  return n * missing + n;\n}\n",
        &["n * missing"],
    ),
    (
        "read_of_an_unresolved_type",
        "let g: Nope = 1;\nfunction main(): number {\n  return g - 1;\n}\n",
        &["return @g - 1"],
    ),
    (
        "parenthesized_operand_rejected",
        "function main(): number {\n  const n = 1;\n  return (\"s\" + n) - 2;\n}\n",
        &["(\"s\" + n) - 2"],
    ),
    (
        "comparison_no_overlap",
        "function main(): number {\n  const x = 1;\n  if (x === \"a\") {\n    return 1;\n  }\n  return 0;\n}\n",
        &["x === \"a\""],
    ),
    (
        "compound_assignment_rejected",
        "function main(): number {\n  let s = \"a\";\n  s %= 2;\n  return 1;\n}\n",
        &[],
    ),
    (
        "unary_around",
        "function main(): boolean {\n  return !missing;\n}\n",
        &["missing"],
    ),
    // Conditions.
    (
        "condition_unresolved",
        "function main(): number {\n  let i = 0;\n  while (missing) {\n    i = i + 1;\n  }\n  if (i > nope) {\n    return 1;\n  }\n  return 0;\n}\n",
        // (`i > nope` compares a value with the placeholder since
        // INT-020, which compares any two values TypeScript compares.)
        &["missing", "nope"],
    ),
    (
        "conditional_and_logical",
        "function main(): number {\n  const a = 1;\n  const b = a > 0 ? missing : 2;\n  const c = a > 0 && nope;\n  return b;\n}\n",
        &["a > 0 ? missing : 2", "a > 0 && nope"],
    ),
    (
        "typeof_around",
        "function f(a: string): number {\n  return 0;\n}\nfunction main(): number {\n  const n = 1;\n  const s: string = typeof n === \"number\";\n  const t: string = typeof n !== `string`;\n  f(typeof n === \"number\");\n  return typeof n === \"number\";\n}\n",
        &[
            "s: string = @typeof n === \"number\"",
            "typeof n !== `string`",
        ],
    ),
    (
        "operand_left_out_around",
        "function main(): number {\n  const n: number = 1;\n  const m: string = n ?? (({ get v() { return \"a\"; } }).v).length;\n  const k: string = true || (({ get v() { return \"a\"; } }).v).length;\n  return 0;\n}\n",
        &[],
    ),
    (
        "operators_not_lowered_beside",
        "let n = 0;\nfunction f(x: number): number {\n  return x;\n}\nfunction main(): number {\n  const a: string = (n = 1, 2);\n  const b: string = f(++n);\n  n += missing;\n  if (n == nope) {\n    return 1;\n  }\n  other.x = 1;\n  return 0;\n}\n",
        &[],
    ),
    (
        "typeof_unresolved",
        "function main(): number {\n  if (typeof missing === \"string\") {\n    return 1;\n  }\n  return 0;\n}\n",
        &["missing"],
    ),
    // Narrowed reads.
    (
        "narrowed_read_rejected",
        "function f(x: number | string): number {\n  if (typeof x === \"string\") {\n    const n: number = x;\n    return n;\n  }\n  return x;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &["number = @x"],
    ),
    (
        "narrowed_member_missing",
        "function f(x: number | string): number {\n  if (typeof x === \"string\") {\n    return x.nope;\n  }\n  return x;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &["x.nope"],
    ),
    (
        "non_null_around",
        "function f(x: number | undefined): number {\n  const y: string = x!;\n  return missing!;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &["x!", "missing!"],
    ),
    // Keys and elements INT-031 leaves (INT-033).
    (
        "member_key_beside",
        "function f(xs: number[], k: \"length\" | 0): number {\n  return xs[k] + nope;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["xs[k] + nope"],
    ),
    (
        "member_key_receiver_unresolved",
        "function f(k: \"length\" | 0): number {\n  return nope[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["nope[k]"],
    ),
    (
        "member_key_erroneous_receiver",
        "function g(a: number): number[] | string {\n  return [a];\n}\nfunction f(k: \"length\" | 0): unknown {\n  return [g(\"x\")[k]];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\")[k]"],
    ),
    (
        "member_key_read_rejected",
        "function f(x: number[] | string, k: \"length\" | 0): boolean {\n  const v: boolean = x[k];\n  return v;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "intersection_member_element_key_unresolved",
        "function f(x: (number[] & { e?: number }) | string): number | string {\n  return x[nope];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["nope"],
    ),
    (
        "intersection_member_erroneous_receiver",
        "function g(a: number): (number[] & { e?: number }) | number[] {\n  return [a];\n}\nfunction f(i: number): number {\n  return g(\"x\")[i];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\")[i]"],
    ),
    (
        "type_parameter_key_constraint_unresolved",
        "function f<K extends Missing | 0>(xs: number[], k: K): unknown {\n  return xs[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "brand_member_beside",
        "interface I {\n  a?: number;\n}\nfunction f(x: string & I): number {\n  return (x.a ?? 1) + nope;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["(x.a ?? 1) + nope"],
    ),
    (
        "brand_member_erroneous_receiver",
        "type Id = string & { __brand?: \"id\" };\nfunction g(a: number): Id {\n  return \"z\";\n}\nfunction f(): unknown {\n  return [g(\"x\").__brand];\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\").__brand"],
    ),
    (
        "tuple_part_length_rejected",
        "function n(t: [number, string] & { e?: number }): string {\n  return t.length;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "generic_part_argument_rejected",
        "function f<T extends number[]>(x: T & { e?: number }): number {\n  x.push(\"a\");\n  return x.length;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["x.push(\"a\")"],
    ),
    (
        "generic_field_rejected",
        "function f<T extends { a: number }>(x: T & { e?: number }): string {\n  return x.a;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    ),
    (
        "generic_field_erroneous_receiver",
        "function f<T extends { a: number }>(g: (a: number) => T & { e?: number }): number {\n  return g(\"x\").a;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["g(\"x\").a"],
    ),
    // INT-020's constructs (D-274), each with an error in or beside it.
    (
        "template_with_error",
        "function main(): number {\n  const s = `a${missing}b${1}`;\n  return s.length;\n}\n",
        &["missing"],
    ),
    (
        "plus_with_error",
        "function main(): number {\n  const s = \"a\" + missing + 1;\n  return s.length;\n}\n",
        &["missing"],
    ),
    (
        "compound_with_error",
        "let g = 1;\nfunction main(): number {\n  let n = 1;\n  n += missing;\n  g -= \"a\";\n  n ??= 2;\n  return n;\n}\n",
        // A write whose value the checker typed through its error
        // recovery is of the error type: its statement is the placeholder.
        &["n += missing;", "g -= \"a\";"],
    ),
    (
        "update_with_error",
        "function main(): number {\n  let c = \"s\";\n  c++;\n  ++nope;\n  const k = --c;\n  return 0;\n}\n",
        &[],
    ),
    (
        "assignment_value_with_error",
        "function main(): number {\n  let n = 1;\n  const v: string = (n = 2);\n  const w = (n = missing);\n  return n;\n}\n",
        &["(n = 2)", "n = missing"],
    ),
    (
        "comma_void_typeof_with_error",
        "function main(): number {\n  const w = (missing, 1);\n  void nope;\n  const t = typeof other;\n  return w;\n}\n",
        &["missing", "nope", "other"],
    ),
    (
        "bigint_regex_with_error",
        "function main(): number {\n  const b = 1n + 1;\n  const r: number = /a/;\n  const p = BigInt.fromString(1);\n  return 0;\n}\n",
        &["1n + 1", "/a/", "BigInt.fromString(1)"],
    ),
    // INT-034's writes of members and elements, each with an error in a
    // receiver, a key, a value, the target or the operand's type.
    (
        "member_write_receiver_error",
        "function main(): number {\n  missing.p += 1;\n  nope[0]++;\n  return 0;\n}\n",
        &["missing.p += 1", "nope[0]++"],
    ),
    (
        "member_write_key_error",
        "function main(): number {\n  const xs = [1];\n  xs[missing] += 1;\n  const v = (xs[other] = 2);\n  return v;\n}\n",
        &["missing", "other"],
    ),
    (
        "member_write_value_error",
        "function main(): number {\n  const o: { a: number; b?: number } = { a: 1 };\n  o.a += missing;\n  o.b ??= nope;\n  const v = (o.a = other);\n  return v;\n}\n",
        // The checker types each write through its error recovery.
        &["o.a += missing", "o.b ??= nope", "o.a = other"],
    ),
    (
        "member_write_type_error",
        "type O = { a: number; s: string; v: number | bigint | string };\nfunction main(): number {\n  const o: O = { a: 1, s: \"x\", v: 1 };\n  o.a = (o.a += \"s\");\n  o.s++;\n  --o.v;\n  return 0;\n}\n",
        &[],
    ),
    (
        "member_write_missing_property",
        "function main(): number {\n  const o = { a: 1 };\n  o.zz += 1;\n  o.zz++;\n  o.zz ??= 1;\n  return 0;\n}\n",
        &[],
    ),
    (
        "keyed_write_with_error",
        "function f(xs: number[], k: \"length\" | 0): number {\n  xs[k] = missing;\n  xs[k] += nope;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["xs[k] = missing", "xs[k] += nope"],
    ),
    (
        "member_write_beside",
        "function main(): number {\n  const o = { a: 1 };\n  o.a += 1;\n  return missing;\n}\n",
        &["missing"],
    ),
    // INT-036's generic and type-guard calls, each with an error in an
    // argument, in a callback, in the call's own arguments or type
    // arguments, in a guard's body or around the call.
    (
        "generic_method_callback_error",
        "function main(): number {\n  const xs = [1, 2];\n  const ys = xs.map((x) => x + missing);\n  const t = xs.reduce((a, x) => a + nope, 0);\n  return ys.length + t;\n}\n",
        &["x + missing", "a + nope"],
    ),
    (
        "generic_method_rejected",
        "function main(): number {\n  const xs = [1, 2];\n  const ys: string[] = xs.map((x) => x * 2);\n  const zs = xs.map(1);\n  const b: string = Array.isArray(xs);\n  return 0;\n}\n",
        &[],
    ),
    (
        "generic_construct_with_error",
        "function main(): number {\n  const m = new Map<string>();\n  const s = new Set<number>([missing]);\n  const t: Set<string> = new Set([1]);\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "type_guard_call_with_error",
        "function isNum(x: number | string): x is number {\n  return typeof x === \"number\";\n}\nfunction main(): number {\n  const a = isNum(missing);\n  const b = isNum();\n  const v: number | string = a ? 1 : \"s\";\n  if (isNum(v)) {\n    const s: string = v;\n  }\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "type_guard_body_with_error",
        "function isNum(x: number | string): x is number {\n  return missing;\n}\nfunction check(x: unknown): asserts x is string {\n  nope;\n}\nfunction main(): number {\n  check(1);\n  return isNum(1) ? 1 : 0;\n}\n",
        &["missing", "nope"],
    ),
    (
        "predicate_of_an_unresolved_type",
        "function isIt(x: unknown): x is Nope {\n  return true;\n}\nfunction main(u: unknown): number {\n  const g = (x: unknown): x is Other => true;\n  return isIt(u) ? 1 : 0;\n}\n",
        &[],
    ),
    (
        "assertion_call_rejected",
        "function main(u: unknown): number {\n  const check = (x: unknown): asserts x is string => {\n    if (typeof x !== \"string\") { throw new Error(\"no\"); }\n  };\n  check(u);\n  return 0;\n}\n",
        &[],
    ),
    (
        "optional_method_called_plainly",
        "interface Shape {\n  area?(): number;\n}\nfunction main(s: Shape): number {\n  return s.area() + s.area!() + missing;\n}\n",
        // (An argument too many is the pin's error alone since INT-037,
        // I-160: `parameters` below.)
        &["s.area() + s.area!() + missing"],
    ),
    // Parameters and their arguments (INT-037): a default the checker
    // rejects, one with an error in it, of a function and of a closure;
    // an argument too many that is erroneous; a rest argument the call
    // rejects.
    (
        "default_rejected",
        "function f(a: number = \"s\"): number {\n  return a;\n}\nfunction main(): number {\n  return f();\n}\n",
        &["\"s\""],
    ),
    (
        "default_with_error",
        "function f(a: number = nope): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &["nope"],
    ),
    (
        "closure_default_with_error",
        "function main(): number {\n  const k = (a: number = nope): number => a;\n  return k();\n}\n",
        &["nope"],
    ),
    (
        "excess_argument_with_error",
        "function g(x?: number): number {\n  return 1;\n}\nfunction main(): number {\n  return g(1, nope);\n}\n",
        &["g(1, nope)"],
    ),
    (
        "rest_argument_rejected",
        "function g(...xs: number[]): number {\n  return xs.length;\n}\nfunction main(): number {\n  return g(1, \"a\");\n}\n",
        &["g(1, \"a\")"],
    ),
    // A method called under `!` with an error in the call: the callee is
    // searched as a callee, never as a read of the method (no error of
    // the lowering's for `s.m`).
    (
        "non_null_callee_with_error",
        "interface S {\n  m?(x: number): number;\n  n(x: number): number;\n}\nfunction main(s: S): number {\n  const a = s.m!(\"a\");\n  const b = (s.m)!(\"b\");\n  const c = s.n!(\"c\");\n  const d = s.m!!(\"d\");\n  return 0;\n}\n",
        &[],
    ),
    // A predicate that names no parameter (TS1225), of a function, a
    // nested function, an assertion, a closure and an interface's method
    // that another interface inherits: the pin's error covers each.
    (
        "predicate_that_names_no_parameter",
        "function bad(x: unknown): y is string {\n  return true;\n}\nfunction must(x: unknown): asserts y is string {}\nfunction truthy(x: unknown): asserts y {}\ninterface Base {\n  m(x: unknown): y is string;\n  other: Derived | undefined;\n}\ninterface Derived extends Base {\n  n: number;\n}\nfunction main(u: unknown): number {\n  function inner(x: unknown): y is string {\n    return true;\n  }\n  const g = (x: unknown): y is string => true;\n  const h = bad;\n  const k = [u].filter(bad);\n  const i = inner;\n  must(u);\n  truthy(u);\n  return bad(u) && inner(u) && h(u) && i(u) ? k.length : 0;\n}\n",
        &[],
    ),
    // A method read as a value under `!` where the checker rejects the
    // value: the operand of `!` in a value's position is searched as a
    // value, and the method's refusal comes beside the error.
    (
        "non_null_method_value_with_error",
        "function takes(s: string): number {\n  return 1;\n}\nfunction main(xs: number[]): number {\n  return takes(xs.map!);\n}\n",
        &[],
    ),
    (
        "flat_with_error",
        "function main(): number {\n  const xs = [[1], [2]];\n  const a = xs.flat(\"deep\");\n  const b: string[] = xs.flat();\n  return xs.flat(missing).length;\n}\n",
        &["missing"],
    ),
    (
        "generic_function_of_a_package_with_error",
        "import * as session from \"submilli:session\";\nfunction main(): number {\n  const a = session.get<number>(missing);\n  const b = session.get<number, string>(\"k\");\n  const c: string = session.get<number>(\"k\");\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "interface_over_an_array_with_error",
        "interface Tagged extends Array<number> {\n  tag?: string;\n}\nfunction main(xs: Tagged): number {\n  const n: string = xs.flat().length;\n  return xs.map((x) => x + missing).length;\n}\n",
        &["x + missing"],
    ),
    (
        "closure_guard_with_error",
        "function main(): number {\n  const isTwo = (x: number) => x === missing;\n  const g = (x: unknown): x is string => nope;\n  return [1, 2].filter(isTwo).length;\n}\n",
        &["missing", "nope"],
    ),
    // The calls a value's type decides (INT-042), each with an error in an
    // argument, an argument too few, or a value the checker rejects.
    (
        "union_callee_with_error",
        "function main(f: ((x: number) => number) | ((x: number) => string), g: StringConstructor | ((s: string) => string)): number {\n  const a = f(missing);\n  const b: number = f(1);\n  const c = g(nope);\n  return 0;\n}\n",
        &["missing", "nope"],
    ),
    (
        "bounded_callee_with_error",
        "function main<F extends (x: number) => number>(f: F): number {\n  const a = f(missing);\n  const b: string = f(1);\n  return f();\n}\n",
        &["missing"],
    ),
    // A tagged template (INT-045): an error in a substitution, at the
    // template object the tag rejects (TS2345), at a substitution too
    // many (TS2554) and at an unresolved tag.
    (
        "tagged_template_with_error",
        "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction one(s: number): number {\n  return s;\n}\nfunction main(): number {\n  const a = tag`a${missing}b`;\n  const b = one`c`;\n  const c = tag`d${1}e${2}`;\n  const d = nope`f${3}`;\n  const e: number = tag`g${4}`;\n  return 0;\n}\n",
        &[
            "missing",
            "one`c`",
            "tag`d${1}e${2}`",
            "nope`f${3}`",
            "tag`g${4}`",
        ],
    ),
    // A rest parameter of a type parameter's type (INT-050): an error in
    // an argument, a result of another type, and written arguments for a
    // rest of `T` the call does not instantiate (TS2345, the call
    // matched no signature).
    (
        "rest_of_a_type_parameter_with_error",
        "function f<T extends unknown[]>(...xs: T): number {\n  return xs.length;\n}\nfunction g<T extends number[]>(...xs: T): number {\n  const h = (...ys: T): number => ys.length;\n  return h(...xs) + h(1);\n}\nfunction main(): number {\n  const a = f(missing, 1);\n  const b: string = f(1, 2);\n  return g(1);\n}\n",
        &["missing", "h(1)"],
    ),
    // Calls of generic intersections' values and a dispatched field of a
    // type parameter's type (I-213, I-215, INT-050).
    (
        "generic_intersection_call_with_error",
        "function f<F extends ((x: number) => number) | undefined, G extends (x: number) => number>(g: F, h: G & { tag?: 1 }): number {\n  const a = g!(missing);\n  const b: string = g!(1);\n  const c = h(nope);\n  return 0;\n}\nfunction t<F extends () => string>(x: string | { trim: F }): number {\n  const a: number = x.trim();\n  return x.trim(other).length;\n}\n",
        &["missing", "nope", "other"],
    ),
    // A conditional and an array literal of a generic and a plain function
    // at a union of their types (I-247, INT-050).
    (
        "generic_and_plain_functions_with_error",
        "function g<T>(s: readonly string[], x: T): T {\n  return x;\n}\nfunction h(s: readonly string[], x: number): number {\n  return x;\n}\nfunction main(c: boolean): number {\n  const f: typeof g | typeof h = c ? g : missing;\n  const a: (typeof g | typeof h)[] = [g, h, nope];\n  const n: string = c ? g : h;\n  return 0;\n}\n",
        &["c ? g : missing", "nope"],
    ),
    // A failed generic call with a closure argument, the failure
    // elaborated into an object literal argument (I-212, the pin's
    // `compiler/typeArgInferenceWithNull.ts`): the call matched no
    // signature.
    (
        "failed_call_with_a_closure_argument",
        "function fn6<T extends { x: string }>(n: T, fun: (x: T) => void, n2: T): number {\n  return 1;\n}\nfunction main(): number {\n  return fn6({ x: null }, (y) => {}, { x: \"\" });\n}\n",
        &["fn6({ x: null }, (y) => {}, { x: \"\" })"],
    ),
    // The failure elaborated at an array literal's element that is a
    // literal itself (INT-050's review, round 3): the call matched no
    // signature.
    (
        "failed_call_elaborated_at_a_literal_element",
        "function fn<T extends [string]>(n: T, fun: (x: T) => number): number {\n  return fun(n);\n}\nfunction gn<T extends string[]>(n: T, fun: (x: T) => number): number {\n  return fun(n);\n}\nfunction main(): number {\n  return fn([[1]], (y) => 1) + fn([{ a: 1 }], (y) => 1) + gn([[1], \"a\"], (y) => 1);\n}\n",
        &[
            "fn([[1]], (y) => 1)",
            "fn([{ a: 1 }], (y) => 1)",
            "gn([[1], \"a\"], (y) => 1)",
        ],
    ),
    // A call that matched, the error a literal argument's own (an
    // unresolved name): its closure is lowered, and what it refuses is
    // reported beside the error (INT-050's review, round 1).
    (
        "matched_call_with_a_literal_arguments_error",
        "function f<T>(o: { a: T }, k: (x: T) => number): number {\n  return k(o.a);\n}\nfunction main(): number {\n  const v = f({ a: missing }, (x) => {\n    const q = <U extends number[]>(r: [...U, ...U]): number => 1;\n    return 1;\n  });\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        "union_new_with_error",
        "function main(c: typeof TextEncoder | typeof TextDecoder, r: typeof RegExp | typeof TextEncoder): number {\n  const a: string = new c();\n  const b = new c(missing, 1, 2);\n  const d = new r(nope);\n  return 0;\n}\n",
        &["new c()", "new c(missing, 1, 2)", "nope"],
    ),
    (
        "element_call_with_error",
        "function main(s: string, v: string | number): number {\n  const a = s[\"charAt\"](missing);\n  const b: number = v[\"toString\"]();\n  return s[\"nope\"]();\n}\n",
        &["missing"],
    ),
    (
        "asserted_dispatch_with_error",
        "function main(v: string | number): number {\n  const a = v.toString!(missing);\n  const b: number = v.toString!();\n  return 0;\n}\n",
        &[],
    ),
    (
        "brand_call_with_error",
        "interface I {\n  m?(n: number): number;\n}\nfunction main(x: string & I): number {\n  const a = x.m!(missing);\n  const b: string = x.m!(1);\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        // A required method of a brand is of type `undefined` (row
        // `brand-member`, O-135): its call is an error, a placeholder.
        "brand_call_of_undefined",
        "interface I {\n  m(n: number): number;\n}\nfunction main(x: string & I): number {\n  const a = x.m(1);\n  return a;\n}\n",
        &["x.m(1)"],
    ),
    (
        "constraint_call_with_error",
        "interface M {\n  m(n: number): number;\n}\nfunction main<T extends M>(x: T & { e?: number }): number {\n  const a = x.m(missing);\n  const b: string = x.m(1);\n  return 0;\n}\n",
        &["missing"],
    ),
    (
        // A callee that is a call matching no signature is a placeholder,
        // whose error covers the call of it (fuzz profile `callees`).
        "callee_by_type_that_failed",
        "function pick(c: boolean): ((v: number) => string) | ((v: number) => number) {\n  return (v: number) => v;\n}\nfunction mixed(c: boolean): StringConstructor | ((v: unknown) => string) {\n  return String;\n}\nfunction mk(c: boolean): typeof TextEncoder | typeof TextDecoder {\n  return TextEncoder;\n}\nfunction main<F extends (v: number) => number>(g: (c: boolean) => F, c: boolean | null): number {\n  const a = pick(c)(1);\n  const b = mixed(c)(\"x\");\n  const d = new (mk(c))();\n  return g(c)(1);\n}\n",
        &["pick(c)(1)", "mixed(c)(\"x\")", "new (mk(c))()", "g(c)(1)"],
    ),
    (
        "generic_operator_with_error",
        "function main<T extends number>(t: T, o: { n: T }): number {\n  const a = t * missing;\n  const b: string = t + 1;\n  let n = 1;\n  n += nope;\n  o.n++;\n  return t < oops ? 1 : 0;\n}\n",
        &["t * missing", "t + 1", "n += nope;", "oops"],
    ),
    // Callables read as values (INT-052): a function, a static method and
    // an intrinsic of the global scope, a method read off a value and
    // tested, one the value decides, and a method under `!` of mixed
    // groups (I-211), beside the checker's errors in their operands.
    (
        "callables_as_values_with_error",
        "function f(x: string | { at?: (i: number) => string }, y: number | { toFixed?: (n: number) => string }): string {\n  if (x.at) {\n    return y.toFixed!(missing);\n  }\n  return \"\";\n}\nfunction main(): number {\n  const p = parseInt;\n  const l = console.log;\n  const j = JSON.parse;\n  const t = typeof \"a\".charAt;\n  const n: string = p(\"1\");\n  return nope;\n}\n",
        &["missing", "p(\"1\")", "nope"],
    ),
    // Private names and auto-accessors (INT-130).
    (
        "private_name_undeclared",
        "class C {\n  #x = 1;\n  m(): number {\n    return this.#y;\n  }\n}\nfunction main(): number {\n  return new C().m();\n}\n",
        &["this.#y"],
    ),
    (
        "private_name_outside_its_class",
        "class C {\n  #x = 1;\n}\nfunction main(): number {\n  const c = new C();\n  return c.#x;\n}\n",
        &[],
    ),
    (
        "private_name_written_a_wrong_value",
        "class C {\n  #x = 1;\n  m(): number {\n    this.#x = \"a\";\n    return this.#x;\n  }\n}\nfunction main(): number {\n  return new C().m();\n}\n",
        &["\"a\""],
    ),
    (
        "private_method_called_with_a_wrong_argument",
        "class C {\n  #m(n: number): number {\n    return n;\n  }\n  run(): number {\n    return this.#m(\"a\");\n  }\n}\nfunction main(): number {\n  return new C().run();\n}\n",
        &["this.#m(\"a\")"],
    ),
    (
        "private_brand_check_of_an_undeclared_name",
        "class C {\n  #x = 1;\n  has(o: object): boolean {\n    return #y in o;\n  }\n}\nfunction main(): number {\n  return new C().has({}) ? 1 : 0;\n}\n",
        &["#y in o"],
    ),
    (
        "auto_accessor_of_a_wrong_initializer",
        "class C {\n  accessor x: number = \"a\";\n}\nfunction main(): number {\n  const c = new C();\n  c.x = 2;\n  return c.x;\n}\n",
        &[],
    ),
    // `accessor` on a method (TS1275 at the keyword).
    (
        "accessor_modifier_of_a_method",
        "class A {\n  accessor m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  return new A().m();\n}\n",
        &[],
    ),
    // (As a field's of the same initializer.)
    (
        "field_of_a_wrong_initializer",
        "class C {\n  x: number = \"a\";\n}\nfunction main(): number {\n  const c = new C();\n  c.x = 2;\n  return c.x;\n}\n",
        &[],
    ),
];

/// The cases with a construct the lowering does not take, whose error
/// comes beside the checker's: (case, construct).
const BESIDE: &[(&str, &str)] = &[
    // (A conditional a narrowing reference takes, refused, INT-050.)
    (
        "generic_and_plain_functions_with_error",
        "a conditional of the type `(arg0: readonly string[], arg1: number) => number`",
    ),
    (
        "matched_call_with_a_literal_arguments_error",
        // (Two variadic elements: CD-034, INT-091.)
        "the type `<U extends number[]>(r: [...U, ...U]) => number`",
    ),
    // (The comma, `++n` and `+=` lower since INT-020, beside the
    // checker's errors in their values, and `==` since PRF-003, as `===`:
    // case `operators_not_lowered_beside` has no refusal left.)
    ("write_target_left_out", "a `GetAccessor`"),
    ("element_key_searched", "a `GetAccessor`"),
    ("computed_key_searched", "a `GetAccessor`"),
    ("array_spread_searched", "a `GetAccessor`"),
    ("proto_searched", "a `__proto__` property"),
    // (A method read off a value whose value is more than tested has no
    // form yet, INT-054; INT-052.)
    (
        "non_null_method_value_with_error",
        "the method `xs.map` read as a value",
    ),
    // (A `new` of a union lowers since INT-043, CD-015.)
    // (`other.x = 1` lowers since INT-019: its unresolved receiver is the
    // error's placeholder; `o.a += 1` since INT-034.)
];

/// A new directory with `files` (name, text).
fn project(files: &[(String, &str)]) -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "submilli-tsc-errors-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

/// The checker's diagnostics of each case by its file name, as
/// `submilli-tsc check --json` gives them (no lowering, I-052), with each
/// one's code.
fn checker_diagnostics(
    cases: &[(&str, &str, &[&str])],
) -> BTreeMap<String, Vec<(String, Compared)>> {
    let files: Vec<(String, &str)> = cases
        .iter()
        .map(|(name, source, _)| (format!("{name}.ts"), *source))
        .collect();
    let dir = project(&files);
    let mut args = vec!["check".to_string(), "--json".to_string()];
    args.extend(files.iter().map(|(name, _)| name.clone()));
    let output = Command::new(env!("CARGO_BIN_EXE_submilli-tsc"))
        .args(&args)
        .current_dir(&dir)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    // The texts of a list of objects (the chain's `message`, the help's
    // `text`, schema 1), as the projection writes them into `help`.
    let strings = |value: &serde_json::Value, field: &str| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| entry[field].as_str().unwrap().to_string())
            .collect()
    };
    let range = |span: &serde_json::Value| {
        (
            span["start"].as_u64().unwrap(),
            span["end"].as_u64().unwrap(),
        )
    };
    let mut by_file: BTreeMap<String, Vec<(String, Compared)>> = BTreeMap::new();
    for diagnostic in json["diagnostics"].as_array().unwrap() {
        let file = diagnostic["span"]["file"].as_str().unwrap().to_string();
        let mut help = strings(&diagnostic["chain"], "message");
        help.extend(strings(&diagnostic["help"], "text"));
        let notes = diagnostic["related"]
            .as_array()
            .unwrap()
            .iter()
            .map(|related| {
                (
                    range(&related["span"]),
                    related["message"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        by_file.entry(file).or_default().push((
            diagnostic["code"].as_str().unwrap().to_string(),
            (
                diagnostic["severity"].as_str().unwrap().to_string(),
                range(&diagnostic["span"]),
                diagnostic["message"].as_str().unwrap().to_string(),
                help,
                notes,
            ),
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
    by_file
}

fn compared(diagnostic: &Diagnostic) -> Compared {
    let range = |span: Span| {
        assert_eq!(span.file, FILE);
        (u64::from(span.start), u64::from(span.end))
    };
    (
        match diagnostic.severity {
            Severity::Error => "error".to_string(),
            Severity::Warning => "warning".to_string(),
        },
        range(diagnostic.span),
        diagnostic.message.clone(),
        diagnostic.help.clone(),
        diagnostic
            .notes
            .iter()
            .map(|(span, message)| (range(*span), message.clone()))
            .collect(),
    )
}

/// The span of the first `needle` of `source`; with an `@` in it, of
/// the text after the `@` where the whole needle is.
fn span_of(source: &str, needle: &str) -> Span {
    let (before, text) = needle.split_once('@').unwrap_or(("", needle));
    let at = source.find(&format!("{before}{text}")).expect("the needle") + before.len();
    let start = u32::try_from(at).unwrap();
    Span::new(FILE, start, start + u32::try_from(text.len()).unwrap()).unwrap()
}

#[test]
fn each_construct_with_an_error_keeps_the_checkers_diagnostics_and_adds_none() {
    let oracle = checker_diagnostics(CASES);
    let mut failures = Vec::new();
    for (name, source, at) in CASES {
        let Some(expected) = oracle.get(&format!("{name}.ts")) else {
            failures.push(format!("{name}: the checker reports no error"));
            continue;
        };
        // Every diagnostic is the pin's, an error among them.
        if !expected.iter().all(|(code, _)| code.starts_with("TS"))
            || !expected
                .iter()
                .any(|(_, (severity, ..))| severity == "error")
        {
            failures.push(format!("{name}: {expected:?}"));
        }
        // The tree comes back, which the front end validated before it
        // returned it, with the checker's diagnostics alone.
        let checked = match check_script(source, FILE) {
            Ok(checked) => checked,
            Err(error) => {
                failures.push(format!("{name}: {error:?}"));
                continue;
            }
        };
        let api: Vec<Compared> = checked.diagnostics.iter().map(compared).collect();
        let wanted: Vec<Compared> = expected
            .iter()
            .map(|(_, diagnostic)| diagnostic.clone())
            .collect();
        // The checker's, then the lowering's of a construct it does not
        // take, beside them.
        let beside: Vec<String> = BESIDE
            .iter()
            .filter(|(case, _)| case == name)
            .map(|(_, construct)| {
                format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
            })
            .collect();
        let (theirs, ours) = api.split_at(api.len().min(wanted.len()));
        let ours: Vec<&str> = ours
            .iter()
            .map(|(_, _, message, ..)| message.as_str())
            .collect();
        if theirs != wanted.as_slice() || ours != beside {
            failures.push(format!("{name}: {api:#?}\nthe checker's: {wanted:#?}"));
        }
        // What the checker typed through its error recovery is a
        // placeholder.
        let found = placeholders(&checked.typed_ast);
        for text in *at {
            if !found.contains(&span_of(source, text)) {
                failures.push(format!("{name}: no placeholder at `{text}`: {found:?}"));
            }
        }
        // The functions are all there: none is dropped for an error in it,
        // but a second of one name, and one whose own signature the error
        // is in (a predicate that names no parameter: `main` alone is
        // left, the nested function a placeholder).
        let declared = match *name {
            "redeclared" | "write_target_left_out" => 2,
            "predicate_that_names_no_parameter" => 1,
            _ => source.matches("function ").count(),
        };
        // (An intrinsic read as a value adds the function of the tree that
        // calls it, of a name no declaration spells, INT-052.)
        let declared = declared + usize::from(source.contains("= JSON.parse;"));
        if checked.typed_ast.functions.len() != declared {
            failures.push(format!(
                "{name}: {} functions of {declared}",
                checked.typed_ast.functions.len()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_script_with_errors_in_several_functions_gives_every_error_of_each() {
    let source = "function a(): number {\n  return \"x\";\n}\nfunction b(s: string): string {\n  return s - 1;\n}\nfunction c(): number {\n  return a(1) + missing;\n}\nfunction main(): number {\n  const t: string = c();\n  return b(2).length;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Type 'string' is not assignable to type 'number'.",
            "Type 'number' is not assignable to type 'string'.",
            "The left-hand side of an arithmetic operation must be of type 'any', 'number', 'bigint' or an enum type.",
            "Expected 0 arguments, but got 1.",
            "Cannot find name 'missing'.",
            "Type 'number' is not assignable to type 'string'.",
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ]
    );
    assert_eq!(checked.typed_ast.functions.len(), 4);
}

#[test]
fn a_construct_not_lowered_is_reported_beside_the_errors_never_instead() {
    // A class below the top level and an object literal's accessor wait for
    // EXT-001 and PRF-001: their
    // errors come beside the checker's, and an error inside the chain
    // hides neither. Their help says that fixing the errors is not enough.
    let source = "interface P {\n  x: number;\n}\nfunction main(): number {\n  class L {}\n  const p: number = ({ get v() { return 1 - \"a\"; } }).v;\n  return missing;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let found: Vec<(&str, Span)> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.message.as_str(), diagnostic.span))
        .collect();
    assert_eq!(
        found,
        [
            (
                "The right-hand side of an arithmetic operation must be of type 'any', 'number', 'bigint' or an enum type.",
                span_of(source, "\"a\"")
            ),
            ("Cannot find name 'missing'.", span_of(source, "missing")),
            (
                "this compiler cannot lower the class `L` declared below the top level to the runtime's typed AST yet",
                span_of(source, "class L {}")
            ),
            (
                "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
                span_of(source, "get v() { return 1 - \"a\"; }")
            ),
        ]
    );
    // Each with the note of the feature that lifts its gate (PRF-001,
    // D-859).
    for (diagnostic, (construct, feature)) in checked.diagnostics[2..].iter().zip([
        ("class expressions and nested classes", "nested-classes"),
        ("accessors of object literals", "object-accessors"),
    ]) {
        assert_eq!(
            diagnostic.help,
            [
                "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct".to_string(),
                runtime_note(construct, feature)
            ]
        );
    }
    // The statements refused are placeholders; `main` is whole.
    assert_eq!(checked.typed_ast.functions.len(), 1);
}

#[test]
fn a_syntax_error_is_no_tree() {
    // The pin checks nothing of a program with a syntax error: the check
    // is `Err` with the syntax error alone (D-235).
    let source = "function main(): number {\n  return 1 +;\n}\n";
    let failed = check_script(source, FILE).unwrap_err();
    assert_eq!(failed.fatal, None);
    let messages: Vec<&str> = failed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(messages, ["Expression expected."]);
}

#[test]
fn a_refused_statement_keeps_nothing_of_what_it_held() {
    // The inner `Math.max` packs its rest arguments, which the tree keeps
    // by the call's span (`authored_arguments`); the accessor after it
    // is refused (row `object-literal-accessors`, PRF-001), so the statement is a placeholder, and what
    // was kept of the call goes with it: the validator holds every kept
    // span to an expression of the tree.
    let source = "function main(): number {\n  const n = Math.max(Math.max(1, 2, 3), (({ get v() { return \"a\"; } }).v).length);\n  return 0;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet"]
    );
    assert!(checked.typed_ast.authored_arguments.is_empty());
    // And its rest packing (D-704), taken back with the call.
    assert!(checked.typed_ast.rest_packed_calls.is_empty());
    let statement = span_of(
        source,
        "const n = Math.max(Math.max(1, 2, 3), (({ get v() { return \"a\"; } }).v).length);",
    );
    assert_eq!(placeholders(&checked.typed_ast), [statement]);
    // The placeholder stands in the function's body, in the statement's
    // place.
    let typed_ast = &checked.typed_ast;
    let body = typed_ast.try_stmt(typed_ast.functions[0].body).unwrap();
    let TypedStmtKind::Block(statements) = &body.kind else {
        panic!("a block");
    };
    let first = typed_ast.try_stmt(statements[0]).unwrap();
    assert_eq!(first.span, statement);
    let TypedStmtKind::Expr(value) = first.kind else {
        panic!("a placeholder statement");
    };
    assert_eq!(typed_ast.try_expr(value).unwrap().span, statement);
    assert_eq!(statements.len(), 2);
}

#[test]
fn a_function_the_lowering_refuses_is_refused_where_it_is_called() {
    // A function of a `this` parameter, one whose bound is outside the
    // subset and one whose result is are no functions of the tree: the calls of
    // each, lowered before them, are refused with their errors as the
    // roots, and the tree, which comes back whole (INT-026), names no
    // function it lacks and keeps nothing of their parameters.
    let source = "function main(): number {\n  const a = f();\n  const b = g(1);\n  return 0;\n}\nfunction f(this: unknown): number {\n  return 1;\n}\nfunction g<T extends Box<number | symbol>>(x: number): number {\n  return x;\n}\nfunction h(y: number): Box<number | symbol> {\n  return { t: y };\n}\ninterface Box<T> {\n  t: T;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "this compiler cannot lower a `this` parameter to the runtime's typed AST yet",
            "this compiler cannot lower the type `Box<number | symbol>` to the runtime's typed AST yet",
            "this compiler cannot lower the type `Box<number | symbol>` to the runtime's typed AST yet"
        ]
    );
    assert!(checked.typed_ast.authored_parameter_types.is_empty());
    let names: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.name.name.as_str())
        .collect();
    assert_eq!(names, ["main"]);
    assert_eq!(
        placeholders(&checked.typed_ast),
        [
            span_of(source, "const a = f();"),
            span_of(source, "const b = g(1);")
        ]
    );
}

/// The programs of review round 1, each with its diagnostics.
const ROUND_1: &[(&str, &[&str])] = &[
    // Review round 1 (INT-020): a logical assignment whose right operand
    // TypeScript leaves out is searched as the read it is, in a function
    // left out; an update in a statement taken back keeps no operand type.
    (
        "function g(x): number {\n  let o = { a: 1 };\n  o ||= (function () { return { a: 2 }; })();\n  return o.a;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &["Parameter 'x' implicitly has an 'any' type."],
    ),
    (
        "let g = 0;\nfunction main(): number {\n  let n = 0;\n  const a = [n++, g++, (({ get v() { return \"a\"; } }).v).length];\n  const b: string = [n++, missing];\n  return n;\n}\n",
        &[
            "Type 'any[]' is not assignable to type 'string'.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    // Review round 2 (INT-020): `typeof` and `void` of an expression with an
    // error are searched; the value of a member's write used as a value is
    // searched as an expression statement's is.
    (
        "function main(): number {\n  const t: number = typeof (missing + (({ get v() { return \"a\"; } }).v).length);\n  const u: number = void (missing + (({ get v() { return \"b\"; } }).v).length);\n  return 0;\n}\n",
        &[
            "Type 'string' is not assignable to type 'number'.",
            "Cannot find name 'missing'.",
            "Type 'undefined' is not assignable to type 'number'.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function g(x): number {\n  let o = { a: 1 };\n  o.a += (({ get v() { return \"a\"; } }).v).length;\n  const v = (o.a += (({ get v() { return \"b\"; } }).v).length);\n  const w = (o.a = (({ get v() { return \"c\"; } }).v).length);\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        // (The writes lower since INT-034: their values are searched.)
        &[
            "Parameter 'x' implicitly has an 'any' type.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    // INT-020's searches under a placeholder: a template's substitutions,
    // an update of a member, an assignment's value, a member's compound
    // assignment in a function left out.
    (
        "function main(): number {\n  const n: number = `${(({ get v() { return \"a\"; } }).v)}${missing}`;\n  return 0;\n}\n",
        &[
            "Type 'string' is not assignable to type 'number'.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        // (Since INT-034 the update lowers: its key is searched.)
        "function main(): number {\n  const o = { a: 1 };\n  const s: string = o[missing + (({ get v() { return \"a\"; } }).v).length]++;\n  return 0;\n}\n",
        &[
            "Type 'number' is not assignable to type 'string'.",
            "Element implicitly has an 'any' type because expression of type 'any' can't be used to index type '{ a: number; }'.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "let x = 0;\nfunction main(): number {\n  const s: string = (x = [missing, (({ get v() { return \"a\"; } }).v)].length);\n  return 0;\n}\n",
        &[
            "Type 'number' is not assignable to type 'string'.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function g(x): number {\n  const o = { a: 1 };\n  o.a += 1;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        // (The write lowers since INT-034.)
        &["Parameter 'x' implicitly has an 'any' type."],
    ),
    // INT-034: in a function left out, a member's compound assignment and
    // update are searched by their receivers and keys.
    (
        "function g(x): number {\n  const o = [1];\n  o[(({ get v() { return \"a\"; } }).v).length] += 1;\n  (({ get v() { return o; } }).v)[0]++;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Parameter 'x' implicitly has an 'any' type.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    // Review round 4: an expression no error is in, under a placeholder,
    // is walked for its refusals; what a function or interface left out
    // refuses for its syntax is reported.
    (
        "function take(a: number, b: number): number {\n  return a + b;\n}\nfunction g(u: string | string[]): number {\n  return take(\"a\", (({ get v() { return u; } }).v).length);\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function g(u: string | string[]): number {\n  const s: string = (({ get v() { return u; } }).v).length;\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Type 'number' is not assignable to type 'string'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function g(x): number {\n  const o = { get v() { return 1; } };\n  return o.v;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Parameter 'x' implicitly has an 'any' type.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function g(x, y: number = 1): number {\n  return 1;\n}\nfunction main(): number {\n  return 0;\n}\n",
        // The defaulted parameter lowers since INT-037.
        &["Parameter 'x' implicitly has an 'any' type."],
    ),
    (
        "interface I {\n  x: keyof Nope;\n  get y(): number;\n}\nfunction f(i: I): number {\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Cannot find name 'Nope'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    // A missing node (`throw` then a line break) starts at its position:
    // no memo of a start gives it the next token's (the corpus sweep). The
    // `throw` lowers since INT-056, its missing value a placeholder; the
    // statement after it is unreachable code (TS7027, INT-008).
    (
        "throw\na;\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Line break not permitted here.",
            "Cannot find name 'a'.",
            "Unreachable code detected.",
        ],
    ),
    // Review round 3: an operator decides by the checker's type of a
    // placeholder operand, so a refusal the error did not make is
    // reported; refusals of syntax in type declarations; a statement and
    // a function left out are searched; a declaration typed from a failed
    // call adds nothing; an overloaded type guard is refused as before.
    (
        "function f(a: number): bigint {\n  return BigInt(a);\n}\nfunction g(b: bigint): boolean {\n  return b < f(\"x\");\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            // (A comparison of bigints lowers since INT-020.)
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ],
    ),
    (
        // (A syntax the lowering does not take; `export` lowers since
        // INT-025, a documentation comment since INT-118, and the error
        // in it covers its interface.)
        "/** An I. */\ninterface I {\n  x: Nope;\n}\ninterface J {\n  new (x: Nope): J;\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Cannot find name 'Nope'.",
            "Cannot find name 'Nope'.",
            "this compiler cannot lower a `ConstructSignature` to the runtime's typed AST yet",
        ],
    ),
    (
        "function f(): number {\n  return 1;\n}\nfunction f(): number {\n  return (({ get v() { return \"a\"; } }).v).length;\n}\nfunction main(): number {\n  missing = (({ get v() { return \"a\"; } }).v).length;\n  return f();\n}\n",
        &[
            "Duplicate function implementation.",
            "Duplicate function implementation.",
            "Cannot find name 'missing'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "function foo<S extends [string, ...string[]]>(xs: [...S, number]): [...S, number] {\n  return xs;\n}\nfunction main(): number {\n  const t: [number] = [1];\n  const c1 = foo(t);\n  return 0;\n}\n",
        &[
            "Argument of type '[number]' is not assignable to parameter of type '[string, ...string[], number]'.",
            "this compiler cannot lower the type `[string, ...string[]]` to the runtime's typed AST yet",
        ],
    ),
    // Review round 2: both declarations under a suppression directive,
    // which hides nothing (row `suppression-directives`, PRF-002), an
    // unrelated error beside them: the redeclaration's errors cover it.
    (
        "// @ts-ignore\nlet g = 1;\n// @ts-ignore\nlet g = 2;\nfunction main(): number {\n  return missing;\n}\n",
        &[
            "Cannot redeclare block-scoped variable 'g'.",
            "Cannot redeclare block-scoped variable 'g'.",
            "Cannot find name 'missing'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    // A generic function implemented twice: the first is the tree's, and
    // its call lowers.
    (
        "function f<T>(a: T): T {\n  return a;\n}\nfunction f<T, U>(a: T): T {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &[
            "Duplicate function implementation.",
            "Duplicate function implementation.",
        ],
    ),
    (
        // (The second one's doc adds nothing since INT-118: it is left
        // out for the redeclaration alone.)
        "function f(a: number): number {\n  return a;\n}\n/** Two. */\nfunction f(a: number, b?: number): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
        &[
            "Duplicate function implementation.",
            "Duplicate function implementation.",
        ],
    ),
    (
        "let g = 1;\n// @ts-ignore\nlet g = 2;\nfunction main(): number {\n  return g;\n}\n",
        &[
            "Cannot redeclare block-scoped variable 'g'.",
            "Cannot redeclare block-scoped variable 'g'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    (
        "// @ts-ignore\nlet g = 1;\n// @ts-ignore\nlet g = 2;\nfunction main(): number {\n  return g;\n}\n",
        &[
            "Cannot redeclare block-scoped variable 'g'.",
            "Cannot redeclare block-scoped variable 'g'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    (
        "function f(): number {\n  return 1;\n}\n// @ts-expect-error\nfunction f(): number {\n  return 2;\n}\nfunction main(): number {\n  return f();\n}\n",
        &[
            "Duplicate function implementation.",
            "Duplicate function implementation.",
            "Diagnostic suppression directive '@ts-expect-error' has no effect; fix the reported errors",
        ],
    ),
    (
        "const z: string = 1;\nlet g = 1;\n// @ts-ignore\nlet g = 2;\nfunction main(): number {\n  return g;\n}\n",
        &[
            "Type 'number' is not assignable to type 'string'.",
            "Cannot redeclare block-scoped variable 'g'.",
            "Cannot redeclare block-scoped variable 'g'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    (
        "const z: string = 1;\nfunction main(): number {\n  // @ts-ignore\n  break;\n  return 0;\n}\n",
        &[
            "Type 'number' is not assignable to type 'string'.",
            "Jump target cannot cross function boundary.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    (
        "function main(): number {\n  // @ts-ignore\n  break;\n  return 0;\n}\n",
        &[
            "Jump target cannot cross function boundary.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ],
    ),
    (
        "const c: number;\nfunction main(): number {\n  const d: number;\n  return 0;\n}\n",
        &[
            "'const' declarations must be initialized.",
            "'const' declarations must be initialized.",
        ],
    ),
    (
        "function main(): number {\n  const s: number = ({ get v() { return \"a\"; } }).v;\n  return 0;\n}\n",
        &[
            "Type 'string' is not assignable to type 'number'.",
            "this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet",
        ],
    ),
    (
        "interface P {\n  x: number;\n}\nfunction main(): number {\n  const p: number = { x: 1 };\n  return 0;\n}\n",
        &["Type '{ x: number; }' is not assignable to type 'number'."],
    ),
    (
        // The closure, which no error is in, lowers (INT-021).
        "function main(): number {\n  missing(() => 1);\n  return 0;\n}\n",
        &["Cannot find name 'missing'."],
    ),
    (
        "function f(a: number = \"s\"): number {\n  return a;\n}\nfunction main(): number {\n  return 0;\n}\n",
        // The default the checker rejects is a placeholder (INT-037).
        &["Type 'string' is not assignable to type 'number'."],
    ),
    (
        "function g(f: ((x: number) => number) | ((x: number, y?: string) => number)): number {\n  return f(missing);\n}\nfunction main(): number {\n  return 0;\n}\n",
        // The union's signature is its first member's, which the other
        // accepts the arguments of (INT-042): the call lowers.
        &["Cannot find name 'missing'."],
    ),
    (
        "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return id<number, string>(1);\n}\n",
        &["Expected 1 type arguments, but got 2."],
    ),
    (
        "let a = Math.max(1, 2), b = (({ get v() { return \"a\"; } }).v).length;\nfunction main(): number {\n  return 0;\n}\n",
        &["this compiler cannot lower a `GetAccessor` to the runtime's typed AST yet"],
    ),
    (
        "let a = Math.max(1, 2), a = 3;\nfunction main(): number {\n  return 0;\n}\n",
        &[
            "Cannot redeclare block-scoped variable 'a'.",
            "Cannot redeclare block-scoped variable 'a'.",
        ],
    ),
    (
        "let f = 1;\nfunction f(): number {\n  return 1;\n}\nfunction main(): number {\n  return f() + 1;\n}\n",
        &["Duplicate identifier 'f'.", "Duplicate identifier 'f'."],
    ),
];

#[test]
fn each_program_of_review_round_1_gives_its_errors_and_a_whole_tree() {
    // INT-026's first review: a redeclaration or a jump under a
    // suppression directive, which hides nothing (PRF-002), is the pin's
    // error, never an internal failure; a `const`
    // without an initializer is the pin's error alone; a construct the
    // lowering does not take is reported beside the errors, also under a
    // placeholder; an argument's own error does not cover its call's
    // refusal.
    let cases = ROUND_1;
    let mut failures = Vec::new();
    for (source, expected) in cases {
        let checked = match check_script(source, FILE) {
            Ok(checked) => checked,
            Err(error) => {
                failures.push(format!("{source}\n{error:?}"));
                continue;
            }
        };
        let found: Vec<&str> = checked
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        if found != *expected {
            failures.push(format!("{source}\n{found:#?}"));
        }
        // One declaration of each name.
        let mut names: Vec<&str> = checked
            .typed_ast
            .globals
            .iter()
            .map(|global| global.name.name.as_str())
            .chain(
                checked
                    .typed_ast
                    .functions
                    .iter()
                    .map(|function| function.name.name.as_str()),
            )
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        if names.len() != count {
            failures.push(format!("{source}\ntwo declarations of a name: {names:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_statement_of_several_declarators_is_all_or_nothing() {
    // The first declarator lowers, the second is refused: the statement
    // is a placeholder alone, no global or assignment of the first beside
    // it, and nothing kept of its call (INT-026).
    let source = "let a = Math.max(1, 2), b = (({ get v() { return \"a\"; } }).v).length;\nfunction main(): number {\n  return 0;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let typed_ast = &checked.typed_ast;
    assert!(typed_ast.globals.is_empty());
    assert!(typed_ast.rebindable_globals.is_empty());
    assert!(typed_ast.authored_arguments.is_empty());
    assert!(typed_ast.rest_packed_calls.is_empty());
    assert_eq!(typed_ast.top_level_statements.len(), 1);
    assert_eq!(
        placeholders(typed_ast),
        [span_of(
            source,
            "let a = Math.max(1, 2), b = (({ get v() { return \"a\"; } }).v).length;"
        )]
    );
    // A declarator that reads the one before it still lowers.
    let source = "let a = 1, b = a + 1;\nfunction main(): number {\n  return b;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(checked.typed_ast.globals.len(), 2);
}

#[test]
fn a_call_with_type_arguments_of_another_count_matched_no_signature() {
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return id<number, string>(1);\n}\n";
    let checked = check_script(source, FILE).unwrap();
    assert_eq!(
        placeholders(&checked.typed_ast),
        [span_of(source, "id<number, string>(1)")]
    );
}

#[test]
fn a_long_comment_before_a_deep_chain_with_an_error_is_scanned_once() {
    // Every level of `missing + 1 + 1 …` has the error type, and all share
    // the start of `missing`: the comment before it is scanned once, not
    // once per level (review round 3: 47 s for 2.2 MB before the memo).
    let comment = format!("/*{}*/", "c".repeat(1 << 20));
    let chain = " + 1".repeat(20_000);
    let source = format!("function main(): number {{\n  return {comment}missing{chain};\n}}\n");
    let started = std::time::Instant::now();
    let checked = check_script(&source, FILE).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(checked.diagnostics.len(), 1, "{:?}", checked.diagnostics);
    assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn an_overloaded_function_registers_its_implementation_as_before() {
    // The implementation after an overload's signatures is the symbol's
    // registration (review round 3): one whose parameter a call may leave
    // out is a function of the tree since INT-037, and one whose own type
    // has a property is refused for it (O-84, INT-053) and is none, as
    // before INT-026;
    // only a second implementation (TS2393) registers nothing.
    let source = "function g(x: number): number;\nfunction g(x: void): number;\nfunction g(x: void | number): number {\n  return 1;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let names: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.name.name.as_str())
        .collect();
    assert_eq!(names, ["g", "main"], "{:#?}", checked.diagnostics);
    let source = "function g(x: number): number;\nfunction g(x: string): number;\nfunction g(x: string | number): number {\n  return 1;\n}\ng.extra = 1;\nfunction main(): number {\n  return 0;\n}\n";
    let checked = check_script(source, FILE).unwrap();
    let names: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.name.name.as_str())
        .collect();
    assert_eq!(names, ["main"], "{:#?}", checked.diagnostics);
    // O-84's rule reports the write (PRF-013), which covers the function's
    // refusal; what else is reported is the fixed program's (an overload
    // signature, which the feature `overloads` lifts the gate of only).
    let fixed = check_script(&source.replace("g.extra = 1;\n", ""), FILE).unwrap();
    let messages = |diagnostics: &[Diagnostic]| -> Vec<String> {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    };
    let mut expected =
        vec!["Properties on functions are excluded from this language profile.".to_string()];
    expected.extend(messages(&fixed.diagnostics));
    assert_eq!(messages(&checked.diagnostics), expected);
}
