//! What a guard's proof follows past PRF-201 (PRF-213, D-1555 to D-1561; I-900, I-2246,
//! I-2367): a `forEach` in a `try` or past a `break`, elements read past a mark or by a name
//! declared before, the lists of an object's own members and a `for`-`in`, a member given what
//! it may already hold, a flag given itself, the types of a union told apart by `else if`; what
//! a `finally` past a jump gives a flag, and a `catch` that runs where an index reads nothing;
//! each with the program next to it that proves less.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. One that names I-900 or
//! I-2486 is right, and refused all the same.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;

/// A `forEach` whose callback gives a flag tells of each element where it runs on every way
/// on: in a `try`, whose `catch` ends the guard or gives the flag `false`, and past a `break`
/// or a `continue` that the flag, or the elements, decide (D-1555).
#[test]
fn a_for_each_in_a_try_or_past_a_jump_gives_its_flag() {
    check(
        r#"
//// ok: forEach in try
export function f(v: unknown[]): v is string[] {
  let ok = true; try { v.forEach((e) => { if (typeof e !== "string") ok = false; }); } catch {
    return false; } return ok; }

//// ok: forEach in try, finally
export function f(v: unknown[]): v is string[] {
  let ok = true; try { v.forEach((e) => { if (typeof e !== "string") ok = false; }); } finally {
    console.log("x"); } return ok; }

//// ok: forEach in try, catch sets false
export function f(v: unknown[]): v is string[] {
  let ok = true; try { v.forEach((e) => { if (typeof e !== "string") ok = false; }); } catch {
    ok = false; } return ok; }

//// STC0082: forEach in try, catch goes on
export function f(v: unknown[], h: (x: unknown) => void): v is string[] {
  let ok = true; try { v.forEach((e) => { h(e); if (typeof e !== "string") ok = false; }); }
    catch { } return ok; }

//// ok: forEach past a continue
export function f(v: { a: unknown[] }[], n: number): v is { a: string[] }[] {
  let ok = true; for (const r of v) { if (r.a.length === 0) continue; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: forEach past a break
export function f(v: { a: unknown[] }[]): v is { a: string[] }[] {
  let ok = true; for (const r of v) { if (!ok) break; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach past a break with another test
export function f(v: { a: unknown[] }[], n: number): v is { a: string[] }[] {
  let ok = true; for (const r of v) { if (n > 3) break; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach past a continue with another test
export function f(v: { a: unknown[] }[], n: number): v is { a: string[] }[] {
  let ok = true; for (const r of v) { if (n > 3) continue; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach in a catch
export function f(v: unknown[]): v is string[] {
  let ok = true; try { console.log("a"); } catch { v.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: forEach in a try in a loop
export function f(v: { a: unknown[] }[]): v is { a: string[] }[] {
  let ok = true; for (const r of v) { try { r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } finally { console.log("x"); } } return ok; }

//// STC0082: forEach in a try in a loop, finally leaves
export function f(v: unknown[], h: (x: unknown) => void): v is string[] {
  let ok = true; for (const r of [1]) { try { v.forEach((e) => { h(e);
    if (typeof e !== "string") ok = false; }); } finally { break; } } return ok; }

//// STC0082: forEach in a try, finally returns
export function f(v: unknown[], h: (x: unknown) => void): v is string[] {
  let ok = true; try { v.forEach((e) => { h(e); if (typeof e !== "string") ok = false; }); }
    finally { return ok; } }

//// STC0082: forEach past a break in a try
export function f(v: { a: unknown[] }[], n: number): v is { a: string[] }[] {
  let ok = true; for (const r of v) { try { if (n > 3) break; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } finally { console.log("x"); } } return ok; }

//// STC0082: forEach past a call that leaves
export function f(v: { a: unknown[] }[], g: () => boolean): v is { a: string[] }[] {
  let ok = true; for (const r of v) { if (g()) continue; r.a.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach in a try whose catch goes on, and which may throw nothing (I-900)
export function f(v: unknown[][]): v is string[][] {
  let ok = true; for (let i = v.length; i > 0; i--) { try { const row = v[i - 1];
    row.forEach((e) => { if (typeof e !== "string") ok = false; }); } catch { } } return ok; }

//// STC0082: forEach in a try whose catch throws on (I-900)
export function f(v: unknown[], h: () => void): v is string[] {
  let ok = true; try { v.forEach((e) => { h(); if (typeof e !== "string") ok = false; }); }
    catch (x) { throw x; } return ok; }
"#,
    );
}

/// The elements are those of an array however it is written, `v!`, `v[i]!` or a cast of it,
/// and a name declared before the loop is each of them until it is given another value
/// (D-1556).
#[test]
fn elements_are_read_past_a_mark_and_by_a_name_declared_before() {
    check(
        r#"
//// ok: v!.forEach
export function f(v: unknown[] | null): v is string[] {
  if (v === null) return false; let ok = true; v!.forEach((e) => {
    if (typeof e !== "string") ok = false; }); return ok; }

//// ok: for of v[i]!
export function f(v: unknown[][]): v is string[][] {
  for (let i = 0; i < v.length; i++) { for (const e of v[i]!) {
    if (typeof e !== "string") return false; } } return true; }

//// ok: for of v!
export function f(v: unknown[] | null): v is string[] {
  if (v === null) return false; for (const e of v!) { if (typeof e !== "string") return false; }
    return true; }

//// ok: for x of v, x declared before
export function f(v: unknown[]): v is string[] {
  let x: unknown; for (x of v) { if (typeof x !== "string") return false; } return true; }

//// STC0082: for x of v, assigned in the loop
export function f(v: unknown[]): v is string[] {
  let x: unknown; for (x of v) { x = "a"; if (typeof x !== "string") return false; } return true; }

//// STC0082: for x of v, other tested past
export function f(v: unknown[]): v is string[] {
  let x: unknown; for (x of v) { } return typeof x === "string"; }

//// ok: v[i]!.forEach
export function f(v: unknown[][]): v is string[][] {
  let ok = true; for (let i = 0; i < v.length; i++) { v[i]!.forEach((e) => {
    if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: v!.every
export function f(v: unknown[] | null): v is string[] {
  return v !== null && v!.every((e) => typeof e === "string"); }

//// ok: v[i]!.every
export function f(v: unknown[][]): v is string[][] {
  for (let i = 0; i < v.length; i++) { if (!v[i]!.every((e) => typeof e === "string")) return false; } return true; }

//// ok: const row = v[i]!
export function f(v: unknown[][]): v is string[][] {
  for (let i = 0; i < v.length; i++) { const row = v[i]!; for (const e of row) {
    if (typeof e !== "string") return false; } } return true; }

//// ok: for x of, member
export function f(v: { a: unknown }[]): v is { a: string }[] {
  let x: { a: unknown }; for (x of v) { if (typeof x.a !== "string") return false; } return true; }

//// ok: for x of, flag
export function f(v: unknown[]): v is string[] {
  let x: unknown; let ok = true; for (x of v) { if (typeof x !== "string") ok = false; } return ok;
    }

//// STC0082: for x of, function assigns
export function f(v: unknown[]): v is string[] {
  let x: unknown; const g = () => { x = "a"; }; for (x of v) { g();
    if (typeof x !== "string") return false; } return true; }

//// ok: for x of, twice
export function f(v: unknown[], w: unknown[]): v is string[] {
  let x: unknown; for (x of w) { if (typeof x !== "number") console.log("x"); } for (x of v) {
    if (typeof x !== "string") return false; } return true; }

//// STC0082: for x of, narrowed before
export function f(v: unknown[]): v is string[] {
  let x: unknown = "a"; if (typeof x !== "string") return false; for (x of v) { } return true; }

//// STC0082: for x of, tested before the loop
export function f(v: unknown[]): v is string[] {
  let x: unknown = "a"; for (x of v) { const y = "b"; if (typeof y !== "string") return false; }
    return true; }

//// ok: x of values
export function f(v: object): v is Record<string, string> {
  let x: unknown; for (x of Object.values(v)) { if (typeof x !== "string") return false; }
    return true; }

//// ok: v[i]! read by index
export function f(v: unknown[]): v is string[] {
  for (let i = 0; i < v.length; i++) { if (typeof v![i] !== "string") return false; } return true; }

//// ok: cast by index
export function f(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false; for (let i = 0; i < v.length; i++) {
    if (typeof (v as unknown[])[i] !== "string") return false; } return true; }

//// STC0083: length of a cast
export function f(v: unknown): v is string[] {
  return Array.isArray(v) && (v as unknown[]).length === 0; }

//// ok: cast each
export function f(v: unknown): v is string[] {
  return Array.isArray(v) && (v as unknown[]).every((e) => typeof e === "string"); }

//// ok: cast for
export function f(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false; for (const e of v as unknown[]) {
    if (typeof e !== "string") return false; } return true; }

//// ok: cast name
export function f(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false; const xs = v as unknown[]; for (const e of xs) {
    if (typeof e !== "string") return false; } return true; }

//// ok: cast forEach
export function f(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false; let ok = true; (v as unknown[]).forEach((e) => {
    if (typeof e !== "string") ok = false; }); return ok; }

//// STC0082: cast no array
export function f(v: unknown): v is string[] {
  for (const e of v as unknown[]) { if (typeof e !== "string") return false; } return true; }
"#,
    );
}

/// A name of `Object.values(v)`, `keys` or `entries` is the list it was given where nothing
/// else is done with it but reads, and `v` is not written since (D-1557).
#[test]
fn the_lists_of_an_objects_members_are_followed_by_a_name() {
    check(
        r#"
//// ok: const values
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.every((e) => typeof e === "string"); }

//// ok: const values loop
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (const e of values) {
    if (typeof e !== "string") return false; } return true; }

//// ok: const keys
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const keys = Object.keys(v); return keys.every((k) => typeof v[k] === "string"); }

//// ok: const entries
export function f(v: object): v is Record<string, string> {
  const entries = Object.entries(v); for (const [k, e] of entries) {
    if (typeof e !== "string") return false; } return true; }

//// ok: for in
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: values changed
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); values.length = 0;
    return values.every((e) => typeof e === "string"); }

//// STC0082: object written between
export function f(v: Record<string, unknown>, w: Record<string, unknown>): v is Record<string, string> {
  const values = Object.values(v); w.a = 1; return values.every((e) => typeof e === "string"); }

//// STC0082: let values
export function f(v: object): v is Record<string, string> {
  let values: unknown[] = Object.values(v); values = [];
    return values.every((e) => typeof e === "string"); }

//// STC0082: values popped
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); values.pop(); return values.every((e) => typeof e === "string");
    }

//// ok: values by index
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (let i = 0; i < values.length; i++) {
    if (typeof values[i] !== "string") return false; } return true; }

//// STC0083: values length 0
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.length === 0; }

//// ok: member
export function f(v: { m: Record<string, unknown> }): v is { m: Record<string, string> } {
  const values = Object.values(v.m); return values.every((e) => typeof e === "string"); }

//// ok: forEach
export function f(v: object): v is Record<string, string> {
  let ok = true; const values = Object.values(v); values.forEach((e) => {
    if (typeof e !== "string") ok = false; }); return ok; }

//// STC0082: an index over the keys (I-900)
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) {
    if (typeof v[ks[i]] !== "string") return false; } return true; }

//// STC0082: an index over the entries (I-900)
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) {
    if (typeof es[i][1] !== "string") return false; } return true; }

//// STC0082: a pair by a name declared before (I-900)
export function f(v: object): v is Record<string, string> {
  let p: [string, unknown]; for (p of Object.entries(v)) {
    if (typeof p[1] !== "string") return false; } return true; }

//// STC0082: names of a pattern declared before (I-900)
export function f(v: object): v is Record<string, string> {
  let k: string; let e: unknown; for ([k, e] of Object.entries(v)) {
    if (typeof e !== "string") return false; } return true; }

//// STC0082: a new list at each step of an index (I-900)
export function f(v: object): v is Record<string, string> {
  for (let i = 0; i < Object.values(v).length; i++) {
    if (typeof Object.values(v)[i] !== "string") return false; } return true; }
"#,
    );
}

/// The ways a named list may be changed, and what is read of it (D-1557).
#[test]
fn a_list_of_an_objects_members_is_read_as_it_was_made() {
    check(
        r#"
//// STC0082: list given on
export function f(v: object, g: (x: unknown[]) => void): v is Record<string, string> {
  const values = Object.values(v); g(values); return values.every((e) => typeof e === "string"); }

//// STC0082: list by another name
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); const other = values; other.pop();
    return values.every((e) => typeof e === "string"); }

//// STC0082: list third parameter
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.every((e, i, all) => { all.pop();
    return typeof e === "string"; }); }

//// STC0082: list third parameter elsewhere
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); values.forEach((e, i, all) => { all.length = 0; });
    return values.every((e) => typeof e === "string"); }

//// STC0082: entries pair written
export function f(v: object): v is Record<string, string> {
  const entries = Object.entries(v); for (const p of entries) { p[1] = "a"; }
    for (const [k, e] of entries) { if (typeof e !== "string") return false; } return true; }

//// STC0082: entries pair written by index
export function f(v: object): v is Record<string, string> {
  const entries = Object.entries(v); entries[0]![1] = "a";
    return entries.every(([k, e]) => typeof e === "string"); }

//// STC0082: entries pair written by find
export function f(v: object): v is Record<string, string> {
  const entries = Object.entries(v); const p = entries.find((q) => q[0] === "a"); if (p) {
    p[1] = "a"; } return entries.every(([k, e]) => typeof e === "string"); }

//// ok: entries twice
export function f(v: object): v is Record<string, string> {
  const entries = Object.entries(v); if (entries.length === 0) return true;
    for (const p of entries) { console.log(p[0]); }
    return entries.every(([k, e]) => typeof e === "string"); }

//// ok: length first
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); if (values.length === 0) return true;
    return values.every((e) => typeof e === "string"); }

//// ok: length first, in place
export function f(v: object): v is Record<string, string> {
  if (Object.values(v).length === 0) return true;
    return Object.values(v).every((e) => typeof e === "string"); }

//// STC0083: keys length
export function f(v: object): v is Record<string, string> { return Object.keys(v).length === 0; }

//// STC0082: length one
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.length === 1; }

//// STC0082: list of another
export function f(v: object, w: object): v is Record<string, string> {
  const values = Object.values(w); return values.every((e) => typeof e === "string"); }

//// ok: list filter
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.filter((e) => typeof e !== "string").length === 0;
    }

//// ok: list filter named
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); const bad = values.filter((e) => typeof e !== "string");
    return bad.length === 0; }

//// ok: values by index, down
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (let i = values.length - 1; i >= 0; i--) {
    if (typeof values[i] !== "string") return false; } return true; }

//// STC0082: values by index of another
export function f(v: object, w: unknown[]): v is Record<string, string> {
  const values = Object.values(v); for (let i = 0; i < values.length; i++) {
    if (typeof w[i] !== "string") return false; } return true; }

//// STC0082: values by index, from one
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (let i = 1; i < values.length; i++) {
    if (typeof values[i] !== "string") return false; } return true; }

//// STC0083: values by index, more
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (let i = 0; i < values.length; i++) {
    if (typeof values[i] !== "string" || values[i] === "") return false; } return true; }

//// STC0083: values, more
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); for (const e of values) {
    if (typeof e !== "string" || e === "") return false; } return true; }

//// ok: list with a guard by name
function isS(e: unknown): e is string { return typeof e === "string"; }
export function f(v: object): v is Record<string, string> {
  const values = Object.values(v); return values.every(isS); }

//// ok: list, or null
export function f(v: Record<string, unknown> | null): v is Record<string, string> | null {
  if (v === null) return true; const values = Object.values(v);
    return values.every((e) => typeof e === "string"); }

//// ok: list of an element
export function f(v: Record<string, unknown>[]): v is Record<string, string>[] {
  for (const o of v) { const values = Object.values(o); for (const e of values) {
    if (typeof e !== "string") return false; } } return true; }

//// ok: list, let
export function f(v: object): v is Record<string, string> {
  let values = Object.values(v); return values.every((e) => typeof e === "string"); }

//// STC0082: list made before the write in a loop
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const values = Object.values(v); for (const e of values) {
    if (typeof e !== "string") return false; v.x = 1; } return true; }
"#,
    );
}

/// A `for`-`in` meets each member that `Object.values` gives, by its key (D-1557).
#[test]
fn a_for_in_tells_of_each_own_member() {
    check(
        r#"
//// ok: for in, own
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (!Object.hasOwn(v, k)) continue;
    if (typeof v[k] !== "string") return false; } return true; }

//// ok: for in, own and
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (Object.hasOwn(v, k) && typeof v[k] !== "string") return false; }
    return true; }

//// STC0082: for in, not own
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (Object.hasOwn(v, k)) continue;
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: for in, own of another
export function f(v: Record<string, unknown>, w: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (!Object.hasOwn(w, k)) continue;
    if (typeof v[k] !== "string") return false; } return true; }

//// ok: for in, flag
export function f(v: Record<string, unknown>): v is Record<string, string> {
  let ok = true; for (const k in v) { if (typeof v[k] !== "string") ok = false; } return ok; }

//// ok: for in, k declared before
export function f(v: Record<string, unknown>): v is Record<string, string> {
  let k: string; for (k in v) { if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: for in, k assigned
export function f(v: Record<string, unknown>): v is Record<string, string> {
  let k: string; for (k in v) { k = "a"; if (typeof v[k] !== "string") return false; } return true;
    }

//// STC0082: for in of another
export function f(v: Record<string, unknown>, w: Record<string, unknown>): v is Record<string, string> {
  for (const k in w) { if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: for in, break
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (typeof v[k] !== "string") break; } return true; }

//// STC0083: for in, more
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (typeof v[k] !== "string" || k === "a") return false; } return true; }

//// STC0082: for in, inherited skipped wrongly
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (const k in v) { if (k === "x") continue; if (typeof v[k] !== "string") return false; }
    return true; }
"#,
    );
}

/// A test of an object's values that ends a branch tells on, as one that is returned (I-2367,
/// D-1558).
#[test]
fn a_test_of_each_member_of_an_object_tells_past_its_branch() {
    check(
        r#"
//// ok: values test ends a branch
export function f(v: object): v is Record<string, string> {
  if (!Object.values(v).every((e) => typeof e === "string")) return false; return true; }

//// ok: some
export function f(v: object): v is Record<string, string> {
  if (Object.values(v).some((e) => typeof e !== "string")) return false; return true; }

//// ok: else
export function f(v: object): v is Record<string, string> {
  if (Object.values(v).every((e) => typeof e === "string")) { return true; } else { return false; }
    }

//// STC0082: other branch
export function f(v: object): v is Record<string, string> {
  if (Object.values(v).every((e) => typeof e === "string")) { return false; } else { return true; }
    }

//// ok: keys
export function f(v: Record<string, unknown>): v is Record<string, string> {
  if (!Object.keys(v).every((k) => typeof v[k] === "string")) return false; return true; }

//// ok: entries, operand
export function f(v: unknown): v is Record<string, string> {
  if (typeof v !== "object" || v === null || !Object.entries(v).every(([k,
    e]) => typeof e === "string")) return false; return true; }

//// ok: conditional
export function f(v: object): v is Record<string, string> {
  return Object.values(v).every((e) => typeof e === "string") ? true : false; }
"#,
    );
}

/// `w.u = v.u` gives `w` what `v` holds: where `w` is `v`, nothing changes (D-1559).
#[test]
fn a_member_given_what_the_value_holds_there_is_no_write() {
    check(
        r#"
//// ok: w.u = v.u
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string } } {
  const u = v.u; if (typeof u.t !== "string") return false; w.u = v.u; return true; }

//// ok: the name read past
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string } } {
  const u = v.u; w.u = v.u; return typeof u.t === "string"; }

//// ok: w.u = u
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string } } {
  const u = v.u; w.u = u; return typeof u.t === "string"; }

//// STC0082: w.u = other
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }, x: { t: unknown }): v is { u: { t: string } } {
  const u = v.u; w.u = x; return typeof u.t === "string"; }

//// STC0082: by name past another write
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }, x: { t: unknown }): v is { u: { t: string } } {
  const u = v.u; if (typeof u.t !== "string") return false; w.u = x; w.u = u; return true; }

//// STC0082: named twice
export function f(v: { u: { t: unknown }; o: { u: { t: unknown } } }, w: { u: { t: unknown } }): v is { u: { t: string }; o: { u: { t: string } } } {
  if (typeof v.u.t !== "string" || typeof v.o.u.t !== "string") return false; w.u = v.u;
    return true; }

//// STC0082: in elements too
export function f(v: { u: { t: unknown }; o: { u: unknown }[] }, w: { u: { t: unknown } }): v is { u: { t: string }; o: { u: number }[] } {
  if (typeof v.u.t !== "string" || !v.o.every((e) => typeof e.u === "number")) return false;
    w.u = v.u; return true; }

//// STC0082: another member
export function f(v: { u: { t: unknown }; z: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string }; z: { t: unknown } } {
  if (typeof v.u.t !== "string") return false; w.u = v.z; return true; }

//// STC0082: recursive type
type R = { u: R | null; t: unknown }; type S = { u: S | null; t: string };
export function f(v: { u: { u: unknown; t: unknown } }, w: { u: unknown }): v is { u: { u: number; t: string } } {
  if (typeof v.u.t !== "string" || typeof v.u.u !== "number") return false; w.u = v.u; return true;
    }

//// ok: nested member
export function f(v: { a: { u: { t: unknown } } }, w: { u: { t: unknown } }): v is { a: { u: { t: string } } } {
  if (typeof v.a.u.t !== "string") return false; w.u = v.a.u; return true; }

//// STC0082: itself
export function f(v: { u: { t: unknown } }): v is { u: { t: string } } {
  if (typeof v.u.t !== "string") return false; v.u = v.u; return true; }

//// ok: by name, twice
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string } } {
  const u = v.u; if (typeof u.t !== "string") return false; w.u = u; w.u = v.u; return true; }

//// STC0082: of another
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }, x: { u: { t: unknown } }): v is { u: { t: string } } {
  if (typeof v.u.t !== "string") return false; w.u = x.u; return true; }

//// STC0082: index signature
export function f(v: { u: { t: unknown }; m: Record<string, unknown> }, w: { u: { t: unknown } }): v is { u: { t: string }; m: Record<string, number> } {
  if (typeof v.u.t !== "string" || !Object.values(v.m).every((e) => typeof e === "number")) return false; w.u = v.u; return true; }

//// STC0082: by name past a call that writes
export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }, g: () => void): v is { u: { t: string } } {
  const u = v.u; if (typeof u.t !== "string") return false; g(); w.u = u; return true; }

//// STC0082: through a longer path
export function f(v: { a: { u: { t: unknown } } }, w: { a: { u: { t: unknown } } }, x: { u: { t: unknown } }): v is { a: { u: { t: string } } } {
  if (typeof v.a.u.t !== "string") return false; w.a = x; w.a.u = v.a.u; return true; }
"#,
    );
}

/// A flag given itself in a loop is what it was (D-1560).
#[test]
fn a_flag_given_itself_in_a_loop_is_what_it_was() {
    check(
        r#"
//// ok: ok = ok
export function f(v: unknown[]): v is string[] {
  let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; ok = ok; } return ok; }

//// ok: ok = ok && ok before another loop
export function f(v: unknown[]): v is string[] {
  let ok = true; for (const e of v) { ok = ok && ok; } for (const e of v) {
    if (typeof e !== "string") ok = false; } return ok; }

//// STC0083: two flags
export function f(v: unknown[]): v is string[] {
  let a = true; let b = true; for (const e of v) { a = b; if (typeof e !== "string") b = false;
    b = a && b; } return b; }

//// STC0082: two flags given one another
export function f(v: unknown[]): v is string[] {
  let a = true; let b = true; for (const e of v) { if (typeof e !== "string") a = false; b = a;
    a = b; } return a; }
"#,
    );
}

/// Each type of a union is told apart by an `else if`, an array's among them (D-1560).
#[test]
fn the_types_of_a_union_are_told_apart_by_else_if() {
    check(
        r#"
//// ok: else if union
type A = { k: "a"; x: unknown }; type B = { k: "b"; y: unknown }; type T = { k: "a"; x: string }
    | { k: "b"; y: number };
export function f(v: A | B): v is T {
  let ok = false; if (v.k === "a") { ok = typeof v.x === "string"; } else if (v.k === "b") {
    ok = typeof v.y === "number"; } return ok; }

//// ok: original
export function f(v: unknown): v is string[] | string {
  let ok = true; if (Array.isArray(v)) { v.forEach((e) => { if (typeof e !== "string") ok = false;
    }); } else if (typeof v !== "string") ok = false; return ok; }

//// ok: f-for
export function f(v: unknown): v is string[] | string {
  let ok = true; if (Array.isArray(v)) { for (const e of v) {
    if (typeof e !== "string") ok = false; } } else if (typeof v !== "string") ok = false;
    return ok; }

//// ok: f-every
export function f(v: unknown): v is string[] | string {
  let ok = true; if (Array.isArray(v)) { if (!v.every((e) => typeof e === "string")) ok = false; }
    else if (typeof v !== "string") ok = false; return ok; }

//// ok: f-return
export function f(v: unknown): v is string[] | string {
  if (Array.isArray(v)) { return v.every((e) => typeof e === "string"); }
    else if (typeof v !== "string") return false; return true; }

//// ok: f-else
export function f(v: unknown): v is string[] | string {
  let ok = true; if (Array.isArray(v)) { for (const e of v) {
    if (typeof e !== "string") ok = false; } } else { ok = typeof v === "string"; } return ok; }

//// ok: f-scalar
export function f(v: unknown): v is number | string {
  let ok = true; if (typeof v === "number") { } else if (typeof v !== "string") ok = false;
    return ok; }

//// ok: f-obj
export function f(v: unknown): v is { a: string } | string {
  let ok = true; if (typeof v === "object" && v !== null && "a" in v) {
    if (typeof v.a !== "string") ok = false; } else if (typeof v !== "string") ok = false;
    return ok; }

//// ok: f-forreturn
export function f(v: unknown): v is string[] | string {
  if (Array.isArray(v)) { for (const e of v) { if (typeof e !== "string") return false; } }
    else if (typeof v !== "string") return false; return true; }

//// ok: array
export function f(v: unknown): v is string[] {
  let ok = true; if (Array.isArray(v)) { for (const e of v) {
    if (typeof e !== "string") ok = false; } } else ok = false; return ok; }

//// ok: first
export function f(v: unknown): v is string | string[] {
  let ok = true; if (typeof v !== "string") { if (Array.isArray(v)) { for (const e of v) {
    if (typeof e !== "string") ok = false; } } else ok = false; } return ok; }

//// ok: flags
export function f(v: unknown): v is string[] | string {
  let ok = false; if (typeof v === "string") ok = true; else if (Array.isArray(v)) {
    ok = v.every((e) => typeof e === "string"); } return ok; }

//// ok: f-numbers
export function f(v: unknown): v is string[] | number[] {
  let ok = true; if (Array.isArray(v)) {
    ok = v.every((e) => typeof e === "string") || v.every((e) => typeof e === "number"); }
    else ok = false; return ok; }
"#,
    );
}

/// A flag that a `finally` gives a value is given it on the ways of a `break` and a `continue`
/// through it too (D-1560).
#[test]
fn a_finally_past_a_jump_gives_the_flag_its_value() {
    check(
        r#"
//// STC0082: finally sets the flag, past a break
export function f(v: unknown[]): v is string[] {
  let ok = true; for (const r of v) { try { if (typeof r !== "string") { ok = false; break; } }
    finally { ok = true; } } return ok; }

//// STC0082: finally sets the flag, past a continue
export function f(v: unknown[]): v is string[] {
  let ok = true; for (const r of v) { try { if (typeof r !== "string") { ok = false; continue; } }
    finally { ok = true; } } return ok; }

//// STC0082: catch tests the flag, for of
const st = { n: 0 };
function h(): void { if (st.n > 0) throw new Error("x"); }
export function f(v: unknown[]): v is string[] {
  let ok = true; try { for (const e of v) { if (typeof e !== "string") ok = false; h(); } } catch {
    if (!ok) return true; throw new Error("y"); } return ok; }

//// STC0082: finally sets, labeled
export function f(v: unknown[]): v is string[] {
  let ok = true; a: for (const r of v) { for (const q of [1]) { try { if (typeof r !== "string") {
    ok = false; break a; } } finally { ok = true; } } } return ok; }

//// ok: finally sets, a break within
export function f(v: unknown[]): v is string[] {
  let ok = true; let n = 0; try { for (const r of v) { if (typeof r !== "string") { ok = false;
    break; } } } finally { n = 1; } return ok; }

//// STC0082: finally pushes past a break
export function f(v: unknown[]): v is string[] {
  let bad: number = 0; for (const r of v) { try { if (typeof r !== "string") { bad = 1; break; } }
    finally { bad = 0; } } return bad === 0; }

//// STC0082: a finally that sets the flag, past a continue that needs none of it (I-900)
export function f(v: unknown[]): v is string[] {
  let ok = true; for (const e of v) { try { if (e === "skip") continue; } finally {
    if (typeof e !== "string") ok = false; } } return ok; }
"#,
    );
}

/// What an index reads of an array may be missing, by whatever name it is read: the `catch`
/// past its method, its `length` or a loop over it runs (I-2246, D-1561).
#[test]
fn a_catch_past_a_missing_row_runs() {
    check(
        r#"
//// ok: row in bounds
export function f(v: unknown[][]): v is string[][] {
  try { for (let i = 0; i < v.length; i++) { const row = v[i];
    if (!row.every((e) => typeof e === "string")) return false; } return true; } catch {
    return false; } }

//// STC0083: row every missing
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; try { if (row.every((e) => e === "")) { } return typeof v === "string"; }
    catch { return false; } }

//// STC0083: row length missing
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: for of row
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; try { for (const e of row) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: row by a parameter
function empty(row: string[]): boolean { return row.length === 0; }
export function f(v: string | number, xs: string[][]): v is string {
  try { empty(xs[3]); return typeof v === "string"; } catch { return false; } }

//// STC0083: row by a parameter, named
function empty(row: string[]): boolean { return row.every((e) => e === ""); }
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; try { empty(row); return typeof v === "string"; } catch { return false; } }

//// ok: row tested for undefined
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; if (row === undefined) throw new Error("x"); try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: row tested for null strictly
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; if (row === null) throw new Error("x"); try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: row tested for undefined, other way
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; let n = 0; if (row !== undefined) n = 1; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: row truthy
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; if (!row) throw new Error("x"); try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: row truthy in the try
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; try { if (row && row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: row read before
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3]; if (row.length > 5) throw new Error("x"); try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: row or an array
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3] ?? []; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: row or another that may be missing
export function f(v: string | number, xs: string[][]): v is string {
  const row = xs[3] ?? xs[4]; try { if (row.length === 0) { } return typeof v === "string"; }
    catch { return false; } }

//// STC0083: member by a pattern (I-900)
export function f(v: string | number, o: { rows: string[] }): v is string {
  const { rows } = o; try { if (rows.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: element by a pattern
export function f(v: string | number, xs: string[][]): v is string {
  const [row] = xs; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: element of a tuple by a pattern (I-900)
export function f(v: string | number, xs: [string[]]): v is string {
  const [row] = xs; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: assigned let
export function f(v: string | number, xs: string[][]): v is string {
  let row: string[] = []; row = xs[3]; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: assigned let, there
export function f(v: string | number, xs: string[][]): v is string {
  let row = xs[3]; row = ["a"]; try { if (row.length === 0) { } return typeof v === "string"; }
    catch { return false; } }

//// STC0083: assigned by a function
export function f(v: string | number, xs: string[][]): v is string {
  let row: string[] = []; const g = () => { row = xs[3]; }; g(); try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: assigned by a loop
export function f(v: string | number, xs: string[][]): v is string {
  let row: string[]; for (row of xs) { try { if (row.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: a function that returns an array
function rows(xs: string[]): string[] { return xs; }
export function f(v: string | number, xs: string[]): v is string {
  try { if (rows(xs).length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: a function that returns a row
function rows(xs: string[][]): string[] { return xs[3]; }
export function f(v: string | number, xs: string[][]): v is string {
  const row = rows(xs); try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a function that returns what it is given
function same(xs: string[]): string[] { return xs; }
export function f(v: string | number, xs: string[][]): v is string {
  const row = same(xs[3]); try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a constant list
const KINDS = ["a", "b"];
export function f(v: string | number): v is string {
  try { if (KINDS.length === 0 || KINDS.includes("a")) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: rows of rows by every
export function f(v: unknown[][]): v is string[][] {
  try { return v.every((row) => row.every((e) => typeof e === "string")); } catch { return false; }
    }
"#,
    );
}

/// An index that a test tells to be within the array reads an element (D-1561).
#[test]
fn an_index_within_the_array_reads_an_element() {
    check(
        r#"
//// STC0083: loop over an index in place
export function f(v: string | number, xs: string[][]): v is string {
  try { for (const e of xs[3]) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: length in place
export function f(v: string | number, xs: string[][]): v is string {
  try { if (xs[3].length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: row by a loop, the bound of another
export function f(v: string | number, xs: string[][], ys: string[]): v is string {
  for (let i = 0; i < ys.length; i++) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: row by a loop
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: row by a loop, down
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i >= 0; i--) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: row by a while
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) { const row = xs[i]; i++; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: row by a while past the step
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) { i++; const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: row by a loop, popped
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { xs.pop(); const row = xs[i]; try { if (row.length === 0) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: row by a loop, from below
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i--) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: length tested before
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 4) throw new Error("x"); const row = xs[3]; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: length tested too short
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 3) throw new Error("x"); const row = xs[3]; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: row in bounds of a member
export function f(v: string | number, o: { xs: string[][] }): v is string {
  try { for (let i = 0; i < o.xs.length; i++) { const row = o.xs[i]; if (row.length === 0) { } }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: row in bounds of a member that is replaced
export function f(v: string | number, o: { xs: string[][] }): v is string {
  for (let i = 0; i < o.xs.length; i++) { o.xs = []; const row = o.xs[i]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: length kept
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; for (let i = 0; i < n; i++) { const row = xs[i]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: element read in place out of bounds
export function f(v: string | number, xs: number[]): v is string {
  try { const n = xs[9]; return typeof v === "string"; } catch { return false; } }

//// STC0083: the first element past a push (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  xs.push(["a"]); const row = xs[0]; try { if (row.length === 0) { } return typeof v === "string";
    } catch { return false; } }

//// STC0083: the first of three, one of them taken (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 3) throw new Error("x"); xs.pop(); const row = xs[0]; try {
    if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: the indices written out (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 2) throw new Error("x"); for (const i of [0, 1]) { const row = xs[i]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// A test of the length tells of it until an element may be taken from the array (D-1561).
#[test]
fn a_length_is_told_until_the_array_is_shortened() {
    check(
        r#"
//// ok: pop before the loop
export function f(v: unknown, rows: string[][]): v is string {
  rows.pop(); for (let i = 0; i < rows.length; i++) { const row = rows[i]; try { row.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: pop in the loop before
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = 0; i < rows.length; i++) { rows.pop(); const row = rows[i]; try { row.length; }
    catch { return false; } } return typeof v === "string"; }

//// ok: pop in the loop after
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = 0; i < rows.length; i++) { const row = rows[i]; rows.pop(); try { row.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: down, pop after
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = rows.length - 1; i >= 0; i--) { rows.pop(); try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: down, pop between start and test
export function f(v: unknown, rows: string[][]): v is string {
  let i = rows.length - 1; rows.pop(); while (i >= 0) { try { rows[i].length; } catch {
    return false; } i--; } return typeof v === "string"; }

//// STC0083: down, pop before start (I-900)
export function f(v: unknown, rows: string[][]): v is string {
  rows.pop(); for (let i = rows.length - 1; i >= 0; i--) { try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: length by a name, pop
export function f(v: unknown, rows: string[][]): v is string {
  const n = rows.length; rows.pop(); for (let i = 0; i < n; i++) { try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: length by a name
export function f(v: unknown, rows: string[][]): v is string {
  const n = rows.length; for (let i = 0; i < n; i++) { try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a closure told outside, popped
export function f(v: unknown, rows: string[][]): v is string {
  if (rows.length < 1) return typeof v === "string"; const g = () => rows[0].length; rows.pop();
    try { g(); } catch { return false; } return typeof v === "string"; }

//// ok: a closure told outside
export function f(v: unknown, rows: string[][]): v is string {
  if (rows.length < 1) return typeof v === "string"; const g = () => rows[0].length; try { g(); }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a closure told by the module
const rows: string[][] = [["a"]]; if (rows.length < 1) throw new Error("x");
    const g = () => rows[0].length;
export function f(v: unknown): v is string {
  rows.pop(); try { g(); } catch { return false; } return typeof v === "string"; }

//// STC0083: test that pops
export function f(v: unknown, rows: string[][]): v is string {
  if (rows[0].length > (rows.pop() ?? []).length) { try { rows[0].length; } catch { return false; }
    } return typeof v === "string"; }

//// ok: first of a loop
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = 0; i < rows.length; i++) { const row = rows[0]; try { row.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: columns of the first
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = 0; i < rows[0].length; i++) { const row = rows[0]; try { row.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: second of a loop
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = 0; i < rows.length; i++) { const row = rows[1]; try { row.length; } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// [`a_length_is_told_until_the_array_is_shortened`]: by what may shorten it, wherever that is
/// written, and by a number.
#[test]
fn what_may_shorten_an_array_ends_what_its_length_told() {
    check(
        r#"
//// STC0083: pop in a finally past a return
export function f(v: unknown, rows: string[][], n: number): v is string {
  l: { if (rows.length < 1) return typeof v === "string"; try { if (n > 1) break l; } finally {
    rows.pop(); } } try { rows[0].length; } catch { return false; } return typeof v === "string"; }

//// STC0083: pop by another function
function cut(r: string[][]) { r.length = 0; }
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; n > 1 && cut(rows); try { rows[0].length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: length set
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; rows.length = 0; try { rows[0].length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: number test
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; n > 1 && rows.pop(); const r = rows[0]; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: in if
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; if (n > 1) rows.pop(); try { rows[0].length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: ternary
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; n > 1 ? rows.pop() : 0; try { rows[0].length;
    } catch { return false; } return typeof v === "string"; }

//// STC0083: const
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; const q = n > 1 && rows.pop(); try {
    rows[0].length; } catch { return false; } return typeof v === "string"; }

//// STC0083: plain
function cut(r: string[][]) { r.length = 0; }
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; cut(rows); try { rows[0].length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: and
function cut(r: string[][]) { r.pop(); }
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; n > 1 && cut(rows); try { rows[0].length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: and pop
export function f(v: unknown, rows: string[][], n: number): v is string {
  if (rows.length < 1) return typeof v === "string"; n > 1 && rows.pop(); try { rows[0].length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: no test
function cut(r: string[][]) { r.length = 0; }
export function f(v: unknown, rows: string[][], n: number): v is string { cut(rows); try {
  rows[0].length; } catch { return false; } return typeof v === "string"; }

//// STC0083: sorted since (I-900)
export function f(v: unknown, rows: string[][]): v is string {
  if (rows.length < 1) return typeof v === "string"; rows.sort(); rows.reverse(); try {
    rows[0].length; } catch { return false; } return typeof v === "string"; }

//// STC0083: sorted by what shortens
export function f(v: unknown, rows: string[][]): v is string {
  if (rows.length < 1) return typeof v === "string"; rows.sort((a, b) => { rows.length = 0;
    return 0; }); try { rows[0].length; } catch { return false; } return typeof v === "string"; }

//// ok: an index below a number that the length is at least
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 4) throw new Error("x"); for (let i = 0; i < 4; i += 2) { const row = xs[i];
    try { if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: an index below the length, by its number
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length !== 4) throw new Error("x"); for (let i = 0; i < 4; i++) { try {
    if (xs[i].length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: an index below a number that the length may be less than
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 3) throw new Error("x"); for (let i = 0; i < 4; i++) { try {
    if (xs[i].length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: an index below one of two numbers
export function f(v: string | number, xs: string[][], n: number): v is string {
  if (xs.length < 3) throw new Error("x"); let i = 0; if (n > 1 ? i < 3 : i < 5) { i = i; }
    for (let j = 0; n > 1 ? j < 3 : j < 5; j++) { try { if (xs[j].length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: down from a number below
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 3) throw new Error("x"); for (let i = 5; i >= 0; i--) { try {
    if (xs[i].length === 0) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// What was given a missing row, by a default, a part of a pattern, an element or a function,
/// or is read past what a closure or its own name does to the array, is not told to be there
/// (D-1561).
#[test]
fn a_row_that_is_given_or_moved_out_of_sight_may_be_missing() {
    check(
        r#"
//// STC0083: a default that may be missing
export function f(v: string | number, xs: string[][], o: { a?: string[] }): v is string {
  const { a: row = xs[3] } = o; try { if (row.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a part of a list written there
export function f(v: string | number, xs: string[][]): v is string {
  const [[row]] = [[xs[3]]]; try { if (row.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a parameter's default
export function f(v: string | number, xs: string[][]): v is string {
  const g = (r: string[] = xs[3]) => r; const row = g(); try { if (row.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a callback within a function that is given a missing row, asked once before
export function f(v: string | number, xs: string[][], k: number): v is string {
  const q = ["a"]; const z = [1]; const g = (r: string[]): number => { let n = 0; z.forEach(() => {
    if (r.length > 1) n = 1; }); return n; }; try { if (g(q) > 3) k = 1; } catch { return false; }
    const row = xs[3]; try { if (g(row) > 3) k = 1; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the same, asked after
export function f(v: string | number, xs: string[][], k: number): v is string {
  const q = ["a"]; const z = [1]; const g = (r: string[]): number => { let n = 0; z.forEach(() => {
    if (r.length > 1) n = 1; }); return n; }; const row = xs[3]; try { if (g(row) > 3) k = 1; }
    catch { return false; } try { if (g(q) > 3) k = 1; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an index that a closure moves
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const inc = () => { i++; }; while (i < xs.length) { inc(); try {
    if (xs[i].length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: an index that a closure moves, by a name
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const inc = () => { i++; }; while (i < xs.length) { inc(); const row = xs[i]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a length told outside, shortened since
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; xs.pop(); const each = () => { for (let i = 0; i < n; i++) {
    if (xs[i].length === 0) { } } }; try { each(); return typeof v === "string"; } catch {
    return false; } }

//// STC0083: the same by a name
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; xs.pop(); const each = () => { for (let i = 0; i < n; i++) {
    const row = xs[i]; if (row.length === 0) { } } }; try { each(); return typeof v === "string"; }
    catch { return false; } }

//// STC0083: its own list, shortened
export function f(v: string | number): v is string {
  const ys = [["a"], ["b"]]; if (ys.length > 1) { ys.pop(); try { if (ys[1].length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: its own list, shortened, by a name
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; for (const r of xs) ys.push(r); for (let i = 0; i < ys.length; i++) {
    ys.pop(); const row = ys[i]; try { if (row.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: its own list, shortened after
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; for (const r of xs) ys.push(r); for (let i = 0; i < ys.length; i++) {
    const row = ys[i]; ys.pop(); try { if (row.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a member of its own object, given another
export function f(v: string | number): v is string {
  const o = { q: [["a"]] }; if (o.q.length > 0) { o.q = []; const row = o.q[0]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a part that was given a missing row
export function f(v: string | number, xs: string[][]): v is string {
  const { r } = { r: xs[5] }; try { if (r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: an element that was given a missing row
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { xs[i] = xs[i + 1]; try { if (xs[i].length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a list of a missing row
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; try { if (ys[0].length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a function that is given a list of a missing row
export function f(v: string | number, xs: string[][]): v is string {
  const g = (ys: string[][]) => { for (let i = 0; i < ys.length; i++) {
    if (ys[i].length > 3) return 1; } return 2; }; try { if (g([xs[5]]) > 3) { }
    return typeof v === "string"; } catch { return false; } }
"#,
    );
}

/// An index before or past one that is tested, from another index, of the last element, or
/// that a loop takes of the array itself, reads an element (D-1561).
#[test]
fn an_index_beside_the_tested_one_reads_an_element() {
    check(
        r#"
//// ok: the last element
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length === 0) return typeof v === "string"; const p = xs[xs.length - 1]; try {
    if (p.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: t1b the last but one element
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length === 0) return typeof v === "string"; const p = xs[xs.length - 2]; try {
    if (p.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: t1c the last element of none
export function f(v: string | number, xs: string[][]): v is string {
  const p = xs[xs.length - 1]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: t1d the last element by a name of its index
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length === 0) return typeof v === "string"; const last = xs.length - 1;
    const p = xs[last]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: the element before
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 1; i < xs.length; i++) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: t2b the element before the first
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: short of the last, and the next
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length - 1; i++) { const p = xs[i]; const q = xs[i + 1]; try {
    if (p.length === q.length) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: t3b the next past the last
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { const q = xs[i + 1]; try { if (q.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: t3c the next, tested itself
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i + 1 < xs.length; i += 2) { const q = xs[i + 1]; try { if (q.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: t3d up to the last, by <=
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i <= xs.length - 1; i++) { const q = xs[i]; try { if (q.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: t3e past the last, by <=
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i <= xs.length; i++) { const q = xs[i]; try { if (q.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: from another index
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { for (let j = i + 1; j < xs.length; j++) { const p = xs[j];
    try { if (p.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: t4b from another index that goes down
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 3; i > -3; i--) { for (let j = i; j < xs.length; j++) { const p = xs[j]; try {
    if (p.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// ok: the element before, up to the length
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 1; i <= xs.length; i++) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: t14b the element before, past the length
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 1; i <= xs.length + 1; i++) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// An index that a loop takes of the array's own `keys()` or `entries()` reads an element
/// (D-1561).
#[test]
fn an_index_of_the_arrays_own_keys_reads_an_element() {
    common::check_verdicts_of_iterators(
        r#"
//// ok: keys of the list
export function f(v: string | number, xs: string[][]): v is string {
  for (const i of xs.keys()) { const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: t5b keys of another list
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
  for (const i of ys.keys()) { const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: t5c keys of a list that is shortened
export function f(v: string | number, xs: string[][]): v is string {
  for (const i of xs.keys()) { xs.pop(); const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: the index of a pair
export function f(v: string | number, xs: string[][]): v is string {
  for (const [i] of xs.entries()) { const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// A letter of a text, an element of a list that is written there, the first part of a text,
/// and a member by its own key are there (D-1561).
#[test]
fn what_is_written_or_taken_of_the_value_itself_is_there() {
    check(
        r#"
//// ok: a letter of a text
export function f(v: string | number, s: string): v is string {
  for (let i = 0; i < s.length; i++) { const p = s[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: t8b a letter past a text
export function f(v: string | number, s: string): v is string {
  const p = s[4]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a list written there
export function f(v: string | number): v is string {
  const ks = ["a", "b"]; const p = ks[1]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: t9b past a list written there
export function f(v: string | number): v is string {
  const ks = ["a", "b"]; const p = ks[2]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: t9c a list written there, emptied
export function f(v: string | number): v is string {
  const ks = ["a", "b"]; ks.length = 0; const p = ks[1]; try { if (p.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: t9d a list of the module
const ks = ["a", "b"];
export function f(v: string | number): v is string {
  const p = ks[1]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: t9e a list of the module, emptied by another function
const ks = ["a", "b"]; export function cut(): void { ks.pop(); }
export function f(v: string | number): v is string {
  const p = ks[1]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: the first part of a text
export function f(v: string | number, text: string): v is string {
  const p = text.split(",")[0]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: t10b by a name
export function f(v: string | number, text: string): v is string {
  const parts = text.split(","); const p = parts[0]; try { if (p.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: t10c the second part
export function f(v: string | number, text: string): v is string {
  const p = text.split(",")[1]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: t10d the first part of an empty text by none
export function f(v: string | number, text: string): v is string {
  const p = text.split("")[0]; try { if (p.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member by its key
export function f(v: string | number, m: Record<string, string[]>): v is string {
  for (const k of Object.keys(m)) { const p = m[k]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: t11b a member by a for-in
export function f(v: string | number, m: Record<string, string[]>): v is string {
  for (const k in m) { const p = m[k]; try { if (p.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: t11c a member by the key of another
export function f(v: string | number, m: Record<string, string[]>, o: Record<string, string[]>): v is string {
  for (const k of Object.keys(o)) { const p = m[k]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a way down past none of its own (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  let i = xs.length; while (i > 0) { i--; const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: a break where it is past
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; ; i++) { if (i >= xs.length) break; const p = xs[i]; try { if (p.length === 0) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a member replaced by its key
export function f(v: string | number, m: Record<string, string[]>, o: { m: Record<string, string[]> }): v is string {
  for (const k of Object.keys(o.m)) { o.m = m; const p = o.m[k]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: a row whose test a jump of its loop follows
export function f(v: string | number, xs: string[][]): v is string {
  for (const r of xs) { const p = r[0]; if (p === undefined) continue; try { if (p.length === 0) {
    } } catch { return false; } } return typeof v === "string"; }

//// ok: sorted since, by a name
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; xs.sort(); const p = xs[0]; try {
    if (p.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a row of a row within it (I-2486)
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) { for (let j = 0; j < xs[i].length; j++) {
    const p = xs[i][j]; try { if (p.length === 0) { } } catch { return false; } } }
    return typeof v === "string"; }

//// STC0083: a member that an in tells of (I-2486)
export function f(v: string | number, m: Record<string, string[]>): v is string {
  if (!("a" in m)) return typeof v === "string"; const p = m["a"]; try { if (p.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: the first by a function, past a test of the length (I-2486)
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; const p = first(xs); try { if (p.length === 0) {
    } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// An index that goes down from any distance before the length, and one that a test tells to
/// be past the first, reads an element where both ends are told; and what is right but told by
/// no such test (D-1561, I-2486).
#[test]
fn an_index_with_both_ends_told_reads_an_element() {
    check(
        r#"
//// ok: down from the length, the one before
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length; i > 0; i--) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: the same by >=
export function f(v: string | number, xs: string[][]): v is string {
  let i = xs.length; while (i >= 1) { const p = xs[i - 1]; try { if (p.length === 0) { } } catch {
    return false; } i--; } return typeof v === "string"; }

//// STC0083: down from the length itself
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length; i > 0; i--) { const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: down from the length, to one before the first
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length; i >= 0; i--) { const p = xs[i - 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: down from the length, shortened
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length; i > 0; i--) { xs.pop(); const p = xs[i - 1]; try { if (p.length === 0) {
    } } catch { return false; } } return typeof v === "string"; }

//// ok: down from the last but one, the next
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 2; i >= 0; i--) { const p = xs[i + 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: down from the last, the next
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i >= 0; i--) { const p = xs[i + 1]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: down while more than minus one
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i > -1; i--) { const p = xs[i]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: down while no less than minus one
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i >= -1; i--) { const p = xs[i]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: the one before, past a test of the index
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { if (i > 0) { const p = xs[i - 1]; try {
    if (p.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: the one before, past another test of the index
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { if (i >= 0) { const p = xs[i - 1]; try {
    if (p.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// ok: the first of what is added to others
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [...xs, ["b"]]; const p = ys[0]; try { if (p.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: the second of what is added to others
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [...xs, ["b"]]; const p = ys[1]; try { if (p.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: an index that is not the length (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i !== xs.length; i++) { const p = xs[i]; try { if (p.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: down to an index that is not minus one (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i !== -1; i--) { const p = xs[i]; try { if (p.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: up to another index that is within it (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { for (let j = 0; j <= i; j++) { const p = xs[j]; try {
    if (p.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: a member of a record that is written there (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  const m: Record<string, string[]> = { a: [] }; const p = m["a"]; try { if (p.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: an element of a list written there that is shortened since (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [["a"]]; const p = ys[0]; ys.pop(); try { if (p.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: what a parameter gets by default of its own function (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  const g = (r: string[] = g()): string[] => r; const p = g(["a"]); try { if (p.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: down from a name of less than the length (I-2486)
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length - 1; for (let i = n; i >= 0; i--) { const p = xs[i]; try {
    if (p.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: down from a name of the length
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; for (let i = n - 1; i >= 0; i--) { const p = xs[i]; try {
    if (p.length === 0) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// The refusal of a guard that tests one member of each element names the member that is open,
/// by whatever loop or method the elements are read (D-1560).
#[test]
fn an_open_member_of_an_element_is_named() {
    let guard = |body: &str| {
        format!(
            "export function f(v: {{ a: unknown; b: unknown }}[], g: string[]): v is {{ a: string; b: number }}[] {{\n  {body}\n}}\n"
        )
    };
    let named = "whose `e.b` no test shows to be `number`";
    for (body, is_named) in [
        (
            "for (const e of v) { if (typeof e.a !== \"string\") return false; } return true;",
            true,
        ),
        ("return v.every((e) => typeof e.a === \"string\");", true),
        ("return !v.some((e) => typeof e.a !== \"string\");", true),
        (
            "let ok = true; v.forEach((e) => { if (typeof e.a !== \"string\") ok = false; }); return ok;",
            true,
        ),
        ("return g.every((e) => e === \"a\");", false),
        // (Each half is tested, though not of one element at once: neither is named.)
        (
            "return v.every((e) => typeof e.a === \"string\") && v.every((e) => typeof e.b === \"number\");",
            false,
        ),
        ("return v.some((e) => typeof e.a === \"string\");", false),
    ] {
        let source = guard(body);
        let (_, found) = common::typecheck_to_typed_ast(&source, submilli_front_end::FileId(4));
        assert!(
            matches!(&found[..], [one] if one.message.contains("does not narrow `v`")
                && one.message.contains(named) == is_named),
            "{source}\n{found:#?}"
        );
    }
}

fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "{}", line(at));
        all
    })
}

/// Each of `programs`, a case with what it is, in bounded time.
fn check_in_time(programs: &[(&str, String)]) {
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// {what}\n{source}"));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            started.elapsed()
        );
    }
}

/// Lists, keys and callbacks: a large guard is told of, or refused, in bounded time.
#[test]
fn the_lists_of_large_guards_are_followed_in_bounded_time() {
    let of_object = "export function f(v: Record<string, unknown>, w: { u: unknown }): v is Record<string, string> {\n  let ok = true;\n";
    let guard = |head: &str, body: String, end: &str| format!("{head}{body}  return {end};\n}}\n");
    let programs = [
        (
            "ok: many lists by names",
            guard(
                of_object,
                lines(300, &|at| {
                    format!(
                        "  const xs{at} = Object.values(v); if (!xs{at}.every((e) => typeof e === \"string\")) return false;"
                    )
                }),
                "ok",
            ),
        ),
        (
            "ok: many reads of one list",
            guard(
                of_object,
                format!(
                    "  const xs = Object.values(v);\n{}",
                    lines(150, &|_| {
                        "  for (const e of xs) { if (typeof e !== \"string\") ok = false; }"
                            .to_string()
                    })
                ),
                "ok",
            ),
        ),
        (
            "ok: many loops by a key",
            guard(
                of_object,
                lines(75, &|_| {
                    "  for (const k in v) { if (typeof v[k] !== \"string\") ok = false; }"
                        .to_string()
                }),
                "ok",
            ),
        ),
    ];
    check_in_time(&programs);
}

/// [`the_lists_of_large_guards_are_followed_in_bounded_time`], of jumps and of members.
#[test]
fn the_jumps_of_large_guards_are_followed_in_bounded_time() {
    let guard = |head: &str, body: String, end: &str| format!("{head}{body}  return {end};\n}}\n");
    let programs = [
        (
            "ok: many jumps and callbacks",
            guard(
                "export function f(v: unknown[][]): v is string[][] {\n  let ok = true;\n  for (const r of v) {\n",
                format!(
                    "{}  }}\n",
                    lines(60, &|_| {
                        "    if (!ok) break; r.forEach((e) => { if (typeof e !== \"string\") ok = false; });"
                            .to_string()
                    })
                ),
                "ok",
            ),
        ),
        (
            "ok: many members given what they are",
            guard(
                "export function f(v: { u: { t: unknown } }, w: { u: { t: unknown } }): v is { u: { t: string } } {\n  if (typeof v.u.t !== \"string\") return false;\n",
                lines(300, &|_| "  w.u = v.u;".to_string()),
                "true",
            ),
        ),
    ];
    check_in_time(&programs);
}

/// [`the_lists_of_large_guards_are_followed_in_bounded_time`], of what may be missing.
#[test]
fn the_rows_of_large_guards_are_followed_in_bounded_time() {
    let head =
        "export function f(v: string | number, xs: string[][]): v is string {\n  let n = 0;\n";
    let guard = |body: String| format!("{head}{body}  return typeof v === \"string\";\n}}\n");
    let programs = [
        (
            "ok: many rows within the array",
            guard(lines(300, &|_| {
                "  for (let i = 0; i < xs.length; i++) { const row = xs[i]; try { if (row.length > 9) n = 1; } catch { return false; } }"
                    .to_string()
            })),
        ),
        (
            "ok: many rows, each past what shortens the array",
            guard(lines(150, &|_| {
                "  xs.pop(); for (let i = 0; i < xs.length; i++) { const row = xs[i]; try { if (row.length > 9) n = 1; } catch { return false; } }"
                    .to_string()
            })),
        ),
        (
            "ok: many tests of the index in one loop",
            guard(format!(
                "  for (let i = 0; i < xs.length; i++) {{\n{}  }}\n",
                lines(200, &|_| {
                    "    if (i > 0) { const row = xs[i - 1]; try { if (row.length > 9) n = 1; } catch { return false; } }"
                        .to_string()
                })
            )),
        ),
        (
            "STC0083: a row by many names",
            guard(format!(
                "  const r0 = xs[3];\n{}  try {{ n += r1000.length; }} catch {{ return false; }}\n",
                lines(1_000, &|at| format!("  const r{} = r{at};", at + 1))
            )),
        ),
        (
            "ok: a row by names that are each given many times",
            guard(format!(
                "  let a0 = xs[0]!;\n  if (a0 === undefined) return typeof v === \"string\";\n  let a1 = a0;\n  let a2 = a0;\n  let a3 = a0;\n{}{}{}  try {{ if (a3.length > 9) n = 1; }} catch {{ return false; }}\n",
                lines(100, &|at| format!("  if (v === {at}) a1 = a0;")),
                lines(100, &|at| format!("  if (v === {at}) a2 = a1;")),
                lines(100, &|at| format!("  if (v === {at}) a3 = a2;"))
            )),
        ),
        (
            "STC0083: a row given in each of many branches",
            guard(format!(
                "  let row: string[] = [];\n{}  try {{ if (row.length > 9) n = 1; }} catch {{ return false; }}\n",
                lines(500, &|at| format!("  if (n > {at}) row = xs[{at}] ?? row;"))
            )),
        ),
        (
            "STC0083: a row by many functions",
            format!(
                "function r0(xs: string[][]): string[] {{ return xs[3]; }}\n{}{}",
                lines(300, &|at| format!(
                    "function r{}(xs: string[][]): string[] {{ return xs.length > {at} ? r{at}(xs) : r{at}(xs); }}",
                    at + 1
                )),
                guard("  const row = r300(xs); try { if (row.length > 9) n = 1; } catch { return false; }\n".to_string())
            ),
        ),
    ];
    check_in_time(&programs);
}
