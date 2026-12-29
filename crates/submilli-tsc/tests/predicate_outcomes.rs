//! How a guard's body keeps an outcome, and what that proves of the value
//! (PRF-169, D-1438 to D-1445; I-900, I-1916): loops of each form, names that a
//! `forEach` assigns, counts and lists of what is wrong, what a `filter` left,
//! and names of members, each with the program next to it that proves less.
//! (The forms before these are in `predicate_proofs.rs`.)
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_iterators};

/// A loop by an index has had every element where it ends, whichever way it goes and
/// whatever else its condition asks: from the first element of its way, by one step
/// in each turn, past the element's test (D-1440).
#[test]
fn a_loop_by_an_index_of_any_form_is_one_over_the_elements() {
    check(
        r#"
//// ok: while
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false; let i = 0;
  while (i < v.length) { if (typeof v[i] !== "string") return false; i++; } return true; }

//// ok: while, named element
export function f(v: unknown[]): v is { a: string }[] { let i = 0; while (i < v.length) {
  const e = v[i]; if (typeof e !== "object" || e === null || !("a" in e) ||
  typeof e.a !== "string") return false; i += 1; } return true; }

//// STC0082: while, no test
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) { i++; }
  return true; }

//// STC0082: while, starts at 1
export function f(v: unknown[]): v is string[] { let i = 1; while (i < v.length) {
  if (typeof v[i] !== "string") return false; i++; } return true; }

//// STC0082: while, step before the test
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) { i++;
  if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: while, skips one
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) {
  if (v[i] === null) { i++; continue; } if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// ok: while, two steps
export function f(v: unknown[]): v is (string | null)[] { let i = 0; while (i < v.length) {
  if (v[i] === null) { i++; continue; } if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// STC0082: while, double step
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) {
  if (typeof v[i] !== "string") return false; i++; i++; } return true; }

//// STC0082: while, index moved before
export function f(v: unknown[]): v is string[] { let i = 0; i = 2; while (i < v.length) {
  if (typeof v[i] !== "string") return false; i++; } return true; }

//// ok: for with an index declared before
export function f(v: unknown[]): v is string[] { let i; for (i = 0; i < v.length; i++) {
  if (typeof v[i] !== "string") return false; } return true; }

//// ok: down
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  for (let i = v.length - 1; i >= 0; i--) { if (typeof v[i] !== "string") return false; }
  return true; }

//// ok: down, > -1
export function f(v: unknown[]): v is string[] { for (let i = v.length - 1; i > -1; i -= 1) {
  if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: down, misses the first
export function f(v: unknown[]): v is string[] { for (let i = v.length - 1; i > 0; i--) {
  if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: down, misses the last
export function f(v: unknown[]): v is string[] { for (let i = v.length - 2; i >= 0; i--) {
  if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: down, from past the last
export function f(v: unknown[]): v is string[] { for (let i = v.length; i >= 0; i--) {
  if (typeof v[i] !== "string") return false; } return true; }

//// ok: while down
export function f(v: unknown[]): v is string[] { let i = v.length - 1; while (i >= 0) {
  if (typeof v[i] !== "string") return false; i--; } return true; }

//// ok: not equal
export function f(v: unknown[]): v is string[] { for (let i = 0; i !== v.length; i++) {
  if (typeof v[i] !== "string") return false; } return true; }

//// ok: up to the last
export function f(v: unknown[]): v is string[] { for (let i = 0; i <= v.length - 1; i++) {
  if (typeof v[i] !== "string") return false; } return true; }

//// ok: two parts, flag
export function f(v: unknown[]): v is string[] { let ok = true; for (let i = 0;
  ok && i < v.length; i++) { ok = typeof v[i] === "string"; } return ok; }

//// ok: two parts, flag last
export function f(v: unknown[]): v is string[] { let ok = true; for (let i = 0;
  i < v.length && ok; i++) { if (typeof v[i] !== "string") ok = false; } return ok; }

//// STC0082: two parts, flag not returned
export function f(v: unknown[]): v is string[] { let ok = true; for (let i = 0;
  ok && i < v.length; i++) { ok = typeof v[i] === "string"; } return true; }

//// ok: while two parts
export function f(v: unknown[]): v is string[] { let ok = true; let i = 0;
  while (ok && i < v.length) { if (typeof v[i] !== "string") ok = false; i++; } return ok; }

//// STC0082: two parts, another bound
export function f(v: unknown[]): v is string[] { for (let i = 0; i < 10 && i < v.length; i++) {
  if (typeof v[i] !== "string") return false; } return true; }
"#,
    );
}

/// The same loops, nested, by other bounds, and with other writes (D-1440).
#[test]
fn a_loop_by_an_index_that_may_miss_an_element_is_none() {
    check(
        r#"
//// STC0082: while, a function steps
export function f(v: unknown[]): v is string[] { let i = 0; const skip = (): void => { i++; };
  while (i < v.length) { if (typeof v[i] !== "string") return false; skip(); i++; } return true; }

//// STC0082: while, break
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) {
  if (i > 4) break; if (typeof v[i] !== "string") return false; i++; } return true; }

//// STC0082: while, continue skips
export function f(v: unknown[], q: boolean[]): v is string[] { let i = 0; while (i < v.length) {
  if (q[i]) { i += 1; continue; } if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// STC0082: while, two rounds
export function f(v: unknown[]): v is string[] { let i = 0; for (const q of [1, 2]) {
  while (i < v.length) { if (q === 2 && typeof v[i] !== "string") return false; i++; } }
  return true; }

//// ok: while in a loop, from the start
export function f(v: unknown[][]): v is string[][] { for (const row of v) { let i = 0;
  while (i < row.length) { if (typeof row[i] !== "string") return false; i++; } } return true; }

//// STC0082: while in a loop, not from the start
export function f(v: unknown[][]): v is string[][] { let i = 0; for (const row of v) {
  while (i < row.length) { if (typeof row[i] !== "string") return false; i++; } } return true; }

//// ok: index loops nested
export function f(v: unknown[][]): v is string[][] { for (let i = 0; i < v.length; i++) {
  const row = v[i]; for (let j = 0; j < row.length; j++) {
  if (typeof row[j] !== "string") return false; } } return true; }

//// STC0082: while, step in the inner loop
export function f(v: unknown[]): v is string[] { let i = 0; while (i < v.length) {
  if (typeof v[i] !== "string") return false; for (const x of [1, 2]) i++; } return true; }

//// STC0082: down, one popped
export function f(v: unknown[]): v is string[] { let i = v.length - 1; v.push(5);
  while (i >= 0) { if (typeof v[i] !== "string") return false; i--; } return true; }

//// STC0082: down, of another
export function f(v: unknown[], w: unknown[]): v is string[] { for (let i = w.length - 1;
  i >= 0; i--) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: up in a down loop
export function f(v: unknown[]): v is string[] { for (let i = v.length - 1; i >= 0; i++) {
  if (typeof v[i] !== "string") return false; } return true; }

//// ok: down, cached
export function f(v: unknown[]): v is string[] { const n = v.length; for (let i = n - 1; i >= 0;
  i--) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: down, cached last
export function f(v: unknown[]): v is string[] { const last = v.length - 1; for (let i = 0;
  i <= last; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: up to the last but one
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length - 1; i++) {
  if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: not equal, moved
export function f(v: unknown[]): v is string[] { for (let i = 0; i !== v.length; i++) {
  if (typeof v[i] !== "string") return false; v.shift(); } return true; }

//// STC0082: cached, wrong ones pushed
export function f(v: unknown[], xs: unknown[]): v is string[] { const n = v.length;
  for (let i = 0; i < n; i++) { xs.push(5); if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: flag last, not known
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; for (let i = 0;
  i < v.length && ok; i++) { ok = typeof v[i] === "string"; } return ok || q; }

//// ok: flag last, given each turn
export function f(v: unknown[]): v is string[] { let ok = true; for (let i = 0;
  i < v.length && ok; i++) { ok = typeof v[i] === "string"; } return ok; }

//// STC0082: flag last, last turn wrong
export function f(v: unknown[]): v is string[] { let ok = true; for (let i = 0;
  i < v.length && ok; i++) { ok = typeof v[i] === "string"; } return true; }

//// STC0082: while, a call that breaks
export function f(v: unknown[], q: () => boolean): v is string[] { let i = 0;
  while (i < v.length) { if (q()) break; if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// STC0082: a step before the read, by &&
export function f(v: unknown[]): v is string[] { let ok = true; let i = 0;
  while (i < v.length) { i++; ok = ok && typeof v[i] === "string"; } return ok; }

//// STC0083: not equal, an element taken out
export function f(v: unknown[]): v is string[] {
  if (!v.every((e) => typeof e === "string")) return false; let i = 0; while (i !== v.length) {
  if (typeof v[i] !== "string") return false; v.shift(); i++; } return true; }

//// STC0083: down, the elements taken out
export function f(v: unknown[], w: unknown[]): v is string[] {
  if (!v.every((e) => typeof e === "string")) return false; for (let i = v.length - 1; i >= 0;
  i--) { if (typeof v[i] !== "string") return false; w.length = 0; } return true; }

//// ok: up, an element taken out past the test
export function f(v: unknown[]): v is string[] {
  if (!v.every((e) => typeof e === "string")) return false; for (let i = 0; i < v.length; i++) {
  if (typeof v[i] !== "string") return false; v.shift(); } return true; }
"#,
    );
}

/// The same of an index that is one past the element until the turn's step (D-1440).
#[test]
fn a_loop_down_by_an_index_past_the_element_steps_before_it_reads() {
    check(
        r#"
//// ok: past, while
export function f(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false; let i = v.length;
  while (i > 0) { i--; if (typeof v[i] !== "string") return false; } return true; }

//// ok: past, for
export function f(v: unknown[]): v is string[] {
  for (let i = v.length; i > 0;) { i -= 1; const e = v[i]; if (typeof e !== "string") return false; }
  return true; }

//// ok: past, at least one, with a flag
export function f(v: unknown[]): v is string[] {
  let ok = true; let i = v.length;
  while (ok && 1 <= i) { --i; if (typeof v[i] !== "string") ok = false; } return ok; }

//// STC0082: past, read before the step
export function f(v: unknown[]): v is string[] {
  let i = v.length; while (i > 0) { if (typeof v[i] !== "string") return false; i--; }
  return true; }

//// STC0082: past, from the last
export function f(v: unknown[]): v is string[] {
  let i = v.length - 1; while (i > 0) { i--; if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: past, the last step first
export function f(v: unknown[]): v is string[] {
  let i = v.length - 1; while (i > 0) { if (typeof v[i] !== "string") return false; i--; }
  return true; }

//// STC0082: past, two steps
export function f(v: unknown[]): v is string[] {
  let i = v.length; while (i > 0) { i--; if (typeof v[i] !== "string") return false; i--; }
  return true; }

//// STC0082: past, a step on one way
export function f(v: unknown[], q: boolean): v is string[] {
  let i = v.length;
  while (i > 0) { if (q) i--; if (typeof v[i] !== "string") return false; if (!q) i--; }
  return true; }

//// STC0082: past, to the second
export function f(v: unknown[]): v is string[] {
  let i = v.length; while (i > 1) { i--; if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: past, one put in
export function f(v: unknown[]): v is string[] {
  let i = v.length; v.push(1);
  while (i > 0) { i--; if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: past, one left out
export function f(v: unknown[]): v is string[] {
  let i = v.length;
  while (i > 0) { i--; if (i === 3) continue; if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: past, no test
export function f(v: unknown[]): v is string[] {
  let i = v.length; while (i > 0) { i--; } return true; }

//// STC0082: past, one put in within
export function f(v: unknown[]): v is string[] {
  let i = v.length;
  while (i > 0) { i--; if (typeof v[i] !== "string") return false; v.unshift(1); } return true; }
"#,
    );
}

/// The second of the pairs of `entries()` is the element (D-1440).
#[test]
fn the_pairs_of_entries_name_the_elements() {
    check_verdicts_of_iterators(
        r#"
//// ok: entries
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  for (const [i, e] of v.entries()) { if (typeof e !== "string") return false; } return true; }

//// ok: entries, no index
export function f(v: unknown[]): v is string[] { for (const [, e] of v.entries()) {
  if (typeof e !== "string") return false; } return true; }

//// STC0082: entries, tests the index
export function f(v: unknown[]): v is string[] { for (const [i, e] of v.entries()) {
  if (typeof i !== "string") return false; } return true; }

//// STC0082: entries, moved
export function f(v: unknown[]): v is string[] { for (const [i, e] of v.entries()) {
  if (typeof e !== "string") return false; if (i === 0) v.reverse(); } return true; }

//// STC0082: entries, let assigned
export function f(v: unknown[]): v is string[] { for (let [i, e] of v.entries()) { e = "a";
  if (typeof e !== "string") return false; } return true; }

//// STC0082: entries, break
export function f(v: unknown[]): v is string[] { for (const [i, e] of v.entries()) {
  if (i > 3) break; if (typeof e !== "string") return false; } return true; }

//// STC0082: entries, of a map
export function f(v: Map<number, unknown>): v is Map<number, string> {
  for (const [i, e] of v.entries()) { if (typeof e !== "string") return false; } return true; }

//// STC0082: entries, break, no index
export function f(v: unknown[], q: number): v is string[] { for (const [, e] of v.entries()) {
  if (q > 3) break; if (typeof e !== "string") return false; } return true; }

//// STC0082: for of, break
export function f(v: unknown[], q: number): v is string[] { for (const e of v) {
  if (q > 3) break; if (typeof e !== "string") return false; } return true; }

//// STC0082: for of, break by a flag
export function f(v: unknown[], q: boolean): v is string[] { for (const e of v) { if (q) break;
  if (typeof e !== "string") return false; } return true; }

//// ok: entries, continue
export function f(v: unknown[]): v is (string | null)[] { for (const [i, e] of v.entries()) {
  if (e === null) continue; if (typeof e !== "string") return false; } return true; }

//// STC0082: entries, labeled
export function f(v: unknown[][]): v is string[][] { out: for (const [i, r] of v.entries()) {
  for (const [j, e] of r.entries()) { if (j > 2) continue out;
  if (typeof e !== "string") return false; } } return true; }

//// ok: entries nested
export function f(v: unknown[][]): v is string[][] { for (const [i, r] of v.entries()) {
  for (const [j, e] of r.entries()) { if (typeof e !== "string") return false; } } return true; }
"#,
    );
}

/// A `forEach` that gives a name one outcome tells of every element by the other
/// (D-1439).
#[test]
fn a_name_that_a_for_each_assigns_is_followed() {
    check(
        r#"
//// ok: forEach flag
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  let ok = true; v.forEach((e) => { if (typeof e !== "string") ok = false; }); return ok; }

//// ok: forEach flag, the other way
export function f(v: unknown[]): v is string[] { let bad = false; v.forEach((e) => {
  if (typeof e !== "string") { bad = true; } }); return !bad; }

//// ok: forEach flag by &&
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  ok = ok && typeof e === "string"; }); return ok; }

//// STC0082: forEach, the last
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  ok = typeof e === "string"; }); return ok; }

//// STC0082: forEach, returns in the callback
export function f(v: unknown[]): v is string[] { v.forEach((e) => {
  if (typeof e !== "string") return false; return true; }); return true; }

//// STC0082: forEach, one way open
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (e === null) return; if (typeof e !== "string") ok = false; }); return ok; }

//// STC0083: forEach, too much
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (typeof e !== "string" || e === "") ok = false; }); return ok; }

//// ok: errors, forEach
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  const errors: string[] = []; v.forEach((e, i) => {
  if (typeof e !== "string") errors.push(`bad ${i}`); }); return errors.length === 0; }

//// ok: count, forEach
export function f(v: unknown[]): v is string[] { let n = 0; v.forEach((e) => {
  if (typeof e !== "string") n++; }); return n === 0; }

//// STC0082: forEach of another
export function f(v: unknown[], w: unknown[]): v is string[] { let ok = true; w.forEach((e) => {
  if (typeof e !== "string") ok = false; }); return ok; }

//// STC0082: forEach, on one way
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach, in a try
export function f(v: unknown[]): v is string[] { let ok = true; try { v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); } catch { } return ok; }

//// STC0082: forEach, true after
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); ok = true; return ok; }

//// STC0082: forEach, true again
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (typeof e !== "string") ok = false; else ok = true; }); return ok; }

//// STC0082: forEach twice, two outcomes
export function f(v: unknown[], w: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); w.forEach(() => { ok = true; }); return ok; }

//// ok: forEach twice
export function f(v: { a: unknown[]; b: unknown[] }): v is { a: string[]; b: number[] } {
  let ok = true; v.a.forEach((e) => { if (typeof e !== "string") ok = false; });
  v.b.forEach((e) => { if (typeof e !== "number") ok = false; }); return ok; }

//// STC0082: forEach twice, one left
export function f(v: { a: unknown[]; b: unknown[] }): v is { a: string[]; b: number[] } {
  let ok = true; v.a.forEach((e) => { if (typeof e !== "string") ok = false; });
  v.a.forEach((e) => { if (typeof e !== "string") ok = false; }); return ok; }

//// ok: forEach nested
export function f(v: unknown[][]): v is string[][] { let ok = true; v.forEach((row) => {
  row.forEach((e) => { if (typeof e !== "string") ok = false; }); }); return ok; }

//// ok: forEach nested, expression
export function f(v: unknown[][]): v is string[][] { let ok = true;
  v.forEach((row) => row.forEach((e) => { if (typeof e !== "string") ok = false; })); return ok; }

//// STC0082: forEach nested, other
export function f(v: unknown[][]): v is string[][] { let ok = true; v.forEach((row) => {
  v[0]?.forEach((e) => { if (typeof e !== "string") ok = false; }); }); return ok; }

//// ok: forEach nested, early return
export function f(v: unknown): v is string[][] { if (!Array.isArray(v)) return false;
  let ok = true; v.forEach((row) => { if (!Array.isArray(row)) { ok = false; return; }
  row.forEach((e) => { if (typeof e !== "string") ok = false; }); }); return ok; }

//// ok: forEach, for within
export function f(v: unknown[][]): v is string[][] { let ok = true; v.forEach((row) => {
  for (const e of row) { if (typeof e !== "string") ok = false; } }); return ok; }

//// ok: forEach of members
export function f(v: unknown): v is { a: string; b: number }[] {
  if (!Array.isArray(v)) return false; let ok = true; v.forEach((e: unknown) => {
  if (typeof e !== "object" || e === null) { ok = false; return; }
  const o = e as Record<string, unknown>; if (typeof o.a !== "string") ok = false;
  if (typeof o.b !== "number") ok = false; }); return ok; }

//// STC0082: forEach of members, one left
export function f(v: unknown): v is { a: string; b: number }[] {
  if (!Array.isArray(v)) return false; let ok = true; v.forEach((e: unknown) => {
  if (typeof e !== "object" || e === null) { ok = false; return; }
  const o = e as Record<string, unknown>; if (typeof o.a !== "string") ok = false; });
  return ok; }

//// ok: forEach, errors of members
export function f(v: unknown): v is { a: string; b: number }[] {
  if (!Array.isArray(v)) return false; const errors: string[] = [];
  v.forEach((e: unknown, i) => { if (typeof e !== "object" || e === null) { errors.push(`${i}
  is no object`); return; } const o = e as Record<string, unknown>;
  if (typeof o.a !== "string") errors.push(`${i}.a`);
  if (typeof o.b !== "number") errors.push(`${i}.b`); }); return errors.length === 0; }

//// STC0082: forEach, a later function assigns
export function f(v: unknown[]): v is string[] { let ok = true; const set = (): void => {
  ok = true; }; v.forEach((e) => { if (typeof e !== "string") ok = false; }); set(); return ok; }

//// STC0082: forEach, writes the element
export function f(v: { a: unknown }[]): v is { a: string }[] { let ok = true; v.forEach((e) => {
  if (typeof e.a !== "string") ok = false; e.a = 5; }); return ok; }

//// STC0082: forEach, writes past
export function f(v: { a: unknown }[]): v is { a: string }[] { let ok = true; v.forEach((e) => {
  if (typeof e.a !== "string") ok = false; }); for (const e of v) e.a = 5; return ok; }

//// STC0082: forEach, the array shrinks
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (typeof e !== "string") ok = false; v.unshift("a"); }); return ok; }

//// ok: if ok in a forEach
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => {
  if (ok) ok = typeof e === "string"; }); return ok; }

//// STC0082: if ok in a forEach, twice
export function f(v: unknown[]): v is string[] { let ok = true; v.forEach((e) => { if (ok) {
  ok = typeof e === "string"; ok = true; } }); return ok; }

//// STC0082: loops that may not run
export function f(v: unknown[], w: unknown[]): v is string[] { let ok = true;
  for (const k of w) { v.forEach((e) => { if (typeof e !== "string") ok = false; }); }
  return ok; }

//// STC0082: forEach in a loop, a turn cut short
export function f(v: unknown[], w: unknown[]): v is string[] { let ok = true; for (let i = 0;
  i < 1; i++) { if (w.includes(1)) continue; v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); } return ok; }
"#,
    );
}

/// A number that is only counted up, and a list that is only added to, tell by whether
/// there is anything in them (D-1438).
#[test]
fn a_count_and_a_list_of_what_is_wrong_are_followed() {
    check(
        r#"
//// ok: count
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n++; } return n === 0; }

//// ok: count, if
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n += 1; } if (n > 0) return false; return true; }

//// STC0082: count, at most one
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n++; } return n <= 1; }

//// STC0082: count, down too
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n++; else n--; } return n === 0; }

//// ok: errors
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  const errors: string[] = []; for (const e of v) {
  if (typeof e !== "string") errors.push("bad"); } return errors.length === 0; }

//// ok: errors, of members
export function f(v: unknown): v is { a: string; b: number } { const errors: string[] = [];
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  if (typeof o.a !== "string") errors.push("a"); if (typeof o.b !== "number") errors.push("b");
  return errors.length === 0; }

//// ok: errors, of members, if
export function f(v: unknown): v is { a: string; b: number } { const errors: string[] = [];
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  if (typeof o.a !== "string") errors.push("a"); if (typeof o.b !== "number") errors.push("b");
  if (errors.length > 0) return false; return true; }

//// STC0082: errors, one left out
export function f(v: unknown): v is { a: string; b: number } { const errors: string[] = [];
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  if (typeof o.a !== "string") errors.push("a"); return errors.length === 0; }

//// STC0082: errors, taken out
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("bad"); } errors.pop();
  return errors.length === 0; }

//// STC0082: list, alias
export function f(v: unknown[]): v is string[] { const errors: string[] = []; const es = errors;
  for (const e of v) { if (typeof e !== "string") errors.push("bad"); } es.pop();
  return errors.length === 0; }

//// STC0082: list, length written
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("bad"); } errors.length = 0;
  return errors.length === 0; }

//// STC0082: list, given away
function clear(x: string[]): void { x.length = 0; }
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("bad"); } clear(errors);
  return errors.length === 0; }

//// STC0082: list, spread added
export function f(v: unknown[], m: string[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push(...m); }
  return errors.length === 0; }

//// ok: list, one and spread added
export function f(v: unknown[], m: string[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a", ...m); }
  return errors.length === 0; }

//// ok: list, bare length
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a"); }
  if (errors.length) return false; return true; }

//// ok: list, joined in a message
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a"); } if (errors.length) {
  console.log(errors.join(", ")); return false; } return true; }

//// ok: list, not length
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a"); } return !errors.length; }

//// STC0082: list, one allowed
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a"); } return errors.length <= 1; }

//// STC0082: list, itself
export function f(v: unknown[]): v is string[] { const errors: string[] = [];
  for (const e of v) { if (typeof e !== "string") errors.push("a"); } return !!errors; }

//// STC0082: list per turn
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  const errors: string[] = []; if (typeof e !== "string") errors.push("a"); n = errors.length; }
  return n === 0; }

//// STC0082: count, reset each turn
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) { n = 0;
  if (typeof e !== "string") n++; } return n === 0; }

//// STC0082: count, from one
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n++; } return n !== 0; }

//// ok: count, not
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") ++n; } return !n; }

//// ok: count, by &&
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) {
  typeof e !== "string" && n++; } return n === 0; }

//// STC0082: count, not a whole step
export function f(v: unknown[], k: number): v is string[] { let n = 0; for (const e of v) {
  if (typeof e !== "string") n += k; } return n === 0; }

//// STC0082: count, given a zero after
export function f(v: unknown[]): v is string[] { let n = 0; v.forEach((e) => {
  if (typeof e !== "string") n++; }); n = 0; return n === 0; }
"#,
    );
}

/// What a `filter` left tells as `some` does, and an array of no element is one of any
/// type (D-1441).
#[test]
fn what_a_filter_left_and_an_empty_array_tell_of_the_elements() {
    check(
        r#"
//// ok: filter length
export function f(v: unknown): v is string[] {
  return Array.isArray(v) && v.filter((e) => typeof e !== "string").length === 0; }

//// ok: filter length, if
export function f(v: unknown[]): v is string[] {
  if (v.filter((e) => typeof e !== "string").length > 0) return false; return true; }

//// STC0082: filter length, the opposite
export function f(v: unknown[]): v is string[] {
  return v.filter((e) => typeof e === "string").length === 0; }

//// ok: empty first
export function f(v: unknown[]): v is string[] { if (v.length === 0) return true;
  for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: empty or every
export function f(v: unknown): v is string[] {
  return Array.isArray(v) && (v.length === 0 || v.every((e) => typeof e === "string")); }

//// STC0082: one is no empty
export function f(v: unknown[]): v is string[] { if (v.length === 1) return true;
  return v.every((e) => typeof e === "string"); }

//// STC0082: empty, of a cast
export function f(v: unknown): v is string[] { if ((v as unknown[]).length === 0) return true;
  return Array.isArray(v) && v.every((e) => typeof e === "string"); }

//// STC0082: empty, other outcome
export function f(v: unknown[]): v is string[] { if (v.length > 0) return true;
  return v.every((e) => typeof e === "string"); }

//// ok: empty, not
export function f(v: unknown[]): v is string[] { if (!v.length) return true;
  return v.every((e) => typeof e === "string"); }

//// STC0082: empty, filled past it
export function f(v: unknown[]): v is string[] { if (v.length === 0) { v.push(5); return true; }
  return v.every((e) => typeof e === "string"); }

//// STC0082: empty, a tuple
export function f(v: unknown[]): v is [string] { return v.length === 0; }

//// ok: empty member
export function f(v: { a: unknown[] }): v is { a: string[] } {
  return v.a.length === 0 || v.a.every((e) => typeof e === "string"); }

//// STC0082: empty other member
export function f(v: { a: unknown[]; b: unknown[] }): v is { a: string[]; b: unknown[] } {
  return v.b.length === 0 || v.a.every((e) => typeof e === "string"); }

//// STC0083: filter length, too much
export function f(v: unknown[]): v is string[] {
  return v.filter((e) => typeof e !== "string" || e === "").length === 0; }

//// ok: filter, named
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string"); return bad.length === 0; }

//// ok: filter, named length
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string").length; return bad === 0; }

//// ok: filter, named, if
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string"); if (bad.length > 0) return false;
  return true; }

//// STC0082: filter, named, taken out
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string"); bad.pop(); return bad.length === 0; }

//// STC0082: filter, named, truthy
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string"); return !!bad; }

//// STC0083: filter, truthy
export function f(v: unknown[]): v is string[] {
  if (v.filter((e) => typeof e !== "string")) return false;
  return v.every((e) => typeof e === "string"); }

//// STC0082: filter, named, then written
export function f(v: unknown[]): v is string[] {
  const bad = v.filter((e) => typeof e !== "string"); v.push(5); return bad.length === 0; }

//// STC0082: filter of another
export function f(v: unknown[], w: unknown[]): v is string[] {
  return w.filter((e) => typeof e !== "string").length === 0; }

//// ok: filter, negated
export function f(v: unknown[]): v is string[] {
  if (!(v.filter((e) => typeof e !== "string").length === 0)) return false; return true; }
"#,
    );
}

/// `if (ok) ok = t;` is `ok = ok && t;` (D-1438).
#[test]
fn a_condition_that_is_asked_only_where_it_holds_is_joined() {
    check(
        r#"
//// ok: if ok
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) {
  if (ok) ok = typeof e === "string"; } return ok; }

//// STC0082: if q
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; for (const e of v) {
  if (q) ok = typeof e === "string"; } return ok; }

//// STC0082: if not ok
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) {
  if (!ok) ok = typeof e === "string"; } return ok; }

//// ok: if ok, block
export function f(v: unknown): v is { a: string; b: string } {
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  let ok = typeof o.a === "string"; if (ok) { ok = typeof o.b === "string"; } return ok; }

//// ok: if bad
export function f(v: unknown): v is { a: string; b: string } {
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  let bad = typeof o.a !== "string"; if (!bad) { bad = typeof o.b !== "string"; } return !bad; }

//// STC0082: if ok, else
export function f(v: unknown): v is { a: string; b: string } {
  if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>;
  let ok = typeof o.a === "string"; if (ok) { } else { ok = typeof o.b === "string"; }
  return ok; }

//// ok: bad or true
export function f(v: unknown[]): v is string[] { let bad = false;
  if (!v.every((e) => typeof e === "string")) bad ||= true; return !bad; }
"#,
    );
}

/// The own members of an object are gone over as an array's elements are, by each
/// form that keeps an outcome (O-506; D-1335).
#[test]
fn the_own_members_of_an_object_are_followed_by_the_same_outcomes() {
    check(
        r#"
//// ok: a flag that a `forEach` over the values gives
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; Object.values(v).forEach((e) => { if (typeof e !== "string") ok = false; }); return ok; }

//// ok: over the entries
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; Object.entries(v).forEach(([k, e]) => { if (typeof e !== "string") ok = false; }); return ok; }

//// ok: over the names, by which each is read
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; const o = v as Record<string, unknown>; Object.keys(o).forEach((k) => { if (typeof o[k] !== "string") ok = false; }); return ok; }

//// STC0082: the flag asks of a number alone
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; Object.values(v).forEach((e) => { if (typeof e === "number") ok = false; }); return ok; }

//// STC0082: a member written past it
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.values(o).forEach((e) => { if (typeof e !== "string") ok = false; }); o["zz"] = 1; return ok; }

//// ok: what a `filter` of the values left
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).filter((e) => typeof e !== "string").length === 0; }

//// ok: by a name
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const bad = Object.values(v).filter((e) => typeof e !== "string"); return bad.length === 0; }

//// ok: of the entries
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).filter(([, e]) => typeof e !== "string").length === 0; }

//// STC0082: a `filter` that left the right ones
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).filter((e) => typeof e === "string").length === 0; }

//// STC0082: there is a right one
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).filter((e) => typeof e === "string").length > 0; }

//// STC0082: a guard given by its name to `filter`
function isS(e: unknown): e is string { return typeof e === "string"; }
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).filter(isS).length === 0; }

//// STC0082: a member written before its length is asked
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; const bad = Object.values(o).filter((e) => typeof e !== "string"); o["zz"] = 1; return bad.length === 0; }

//// ok: a count of the wrong ones
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let bad = 0; for (const e of Object.values(v)) { if (typeof e !== "string") bad++; } return bad === 0; }

//// ok: a list of their names
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const errors: string[] = []; for (const [k, e] of Object.entries(v)) { if (typeof e !== "string") errors.push(k); } return errors.length === 0; }

//// ok: a flag of a loop
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; for (const e of Object.values(v)) { if (typeof e !== "string") ok = false; } return ok; }

//// STC0082: the last value alone
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; let ok = true; for (const e of Object.values(v)) { ok = typeof e === "string"; } return ok; }

//// ok: records in an array
export function g(v: unknown): v is Record<string, number>[] { return Array.isArray(v) && v.every((r) => typeof r === "object" && r !== null && !Array.isArray(r) && Object.values(r).filter((e) => typeof e !== "number").length === 0); }

//// ok: arrays in a record
export function g(v: unknown): v is Record<string, string[]> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((r) => { if (!Array.isArray(r)) return false; let bad = 0; r.forEach((e) => { if (typeof e !== "string") bad++; }); return bad === 0; }); }
"#,
    );
}

/// A pair, and the list of what a call goes over, are read by each use that cannot
/// write them (I-1832).
#[test]
fn a_pair_that_is_only_read_tells_of_the_object() {
    check(
        r#"
//// ok: the names a pattern takes of a pair
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const [k, e] = p; if (typeof e !== "string") return false; } return true; }

//// ok: in a callback, past a hole
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => { const [, e] = p; return typeof e === "string"; }); }

//// ok: by its place
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const { 1: e } = p; if (typeof e !== "string") return false; } return true; }

//// ok: by its length too
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => p.length === 2 && typeof p[1] === "string"); }

//// ok: a third parameter that nothing reads
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.values(o).every((e, _i, _all) => typeof e === "string"); }

//// ok: and of the pairs
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p, _i, _all) => typeof p[1] === "string"); }

//// ok: a guard's argument
function isPair(p: [string, unknown]): p is [string, string] { return typeof p[1] === "string"; }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => isPair(p)); }

//// ok: a guard's argument in a loop
function isPair(p: [string, unknown]): p is [string, string] { return typeof p[1] === "string"; }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { if (!isPair(p)) return false; } return true; }

//// ok: a guard by its name
function isPair(p: [string, unknown]): p is [string, string] { return typeof p[1] === "string"; }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every(isPair); }

//// ok: the argument of a guard that gives it to another
function isPair(p: [string, unknown]): p is [string, string] { return typeof p[1] === "string"; }
function both(q: [string, unknown]): q is [string, string] { return isPair(q); }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => both(p)); }

//// ok: a function within of a parameter of the name
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const fs = [(p: number[]): void => { p[1] = 2; }]; fs.pop(); if (typeof p[1] !== "string") return false; } return true; }

//// ok: a record of records
export function g(v: unknown): v is Record<string, Record<string, string>> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const [, r] = p; if (typeof r !== "object" || r === null) return false; for (const e of Object.values(r)) { if (typeof e !== "string") return false; } } return true; }

//// ok: the names a pattern takes of the value
export function g(v: [unknown, unknown]): v is [string, string] { const [a, b] = v; return typeof a === "string" && typeof b === "string"; }

//// STC0082: the key and no value
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const [e] = p; if (typeof e !== "string") return false; } return true; }

//// STC0082: the key by its place
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const { 0: e } = p; if (typeof e !== "string") return false; } return true; }

//// STC0082: a default stands for a value
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const [, e = "s"] = p; if (typeof e !== "string") return false; } return true; }

//// STC0082: the pair is written before it is named
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { p[1] = "s"; const [, e] = p; if (typeof e !== "string") return false; } return true; }

//// STC0082: a name that is written
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { let [, e] = p; e = "s"; if (typeof e !== "string") return false; } return true; }

//// STC0082: the list is written
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.values(o).every((e, i, all) => { if (i + 1 < all.length) { all[i + 1] = "s"; } return typeof e === "string"; }); }

//// STC0082: the argument of a function that writes it
function set(p: [string, unknown]): boolean { p[1] = "s"; return true; }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => set(p) && typeof p[1] === "string"); }

//// STC0082: the argument of one that gives it to that
function set(p: [string, unknown]): boolean { p[1] = "s"; return true; }
function pass(q: [string, unknown]): boolean { return set(q); }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => pass(p) && typeof p[1] === "string"); }

//// STC0082: the argument of one that keeps it
const kept: [string, unknown][] = [];
function keep(p: [string, unknown]): void { kept.push(p); }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => { keep(p); for (const q of kept) { q[1] = "s"; } return typeof p[1] === "string"; }); }

//// STC0082: the argument of one that writes `arguments` by its rest
function set(...all: [string, unknown][]): boolean { for (const p of all) { p[1] = "s"; } return true; }
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => set(p) && typeof p[1] === "string"); }

//// STC0082: the argument of a function that is not known
export function g(v: unknown, f: (p: [string, unknown]) => boolean): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.entries(o).every((p) => f(p) && typeof p[1] === "string"); }

//// STC0082: what a set gives is no member of it
export function g(v: { s: Set<unknown> }): v is { s: Set<string> } { const [a] = v.s; return typeof a === "string"; }

//// STC0082: a member is written past its name
export function g(v: [unknown, unknown]): v is [string, string] { const [a, b] = v; v[1] = 5; return typeof a === "string" && typeof b === "string"; }
"#,
    );
}

/// The pairs of `Object.entries`, and the array a call goes over, are made for the
/// test: what is written to one is no member of the object (D-1336).
#[test]
fn a_pair_that_is_written_tells_nothing_of_the_object() {
    check(
        r#"
//// ok: an assertion by the pair, read alone
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// ok: a guard that throws, the same
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// ok: a `filter` by the pair
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; if (Object.entries(o).filter((p) => typeof p[1] !== "string").length !== 0) throw new Error("x"); }

//// ok: the two named of the pair, and the name given on
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p, i) => { const [k, e] = p; if (typeof (p[1]) !== "string" || typeof e !== "string") { ok = false; console.log(p[0].length, k, i); } }); if (!ok) throw new Error("x"); }

//// STC0084: the pair is written first, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { p[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: the pair is written first, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { p[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: in one case, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { if (typeof p[1] === "number") p[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: in one case, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { if (typeof p[1] === "number") p[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: by another name, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { const q = p; q[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by another name, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { const q = p; q[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: by its method, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { p.fill("s"); if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by its method, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { p.fill("s"); if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: by a pattern, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { [p[1]] = ["s"]; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by a pattern, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { [p[1]] = ["s"]; if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: by a function within, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { const w = () => { p[1] = "s"; }; w(); if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by a function within, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { const w = () => { p[1] = "s"; }; w(); if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: by a function it is given to, in an assertion
function fill(q: unknown[]): void { q[1] = "s"; }
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { fill(p); if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by a function it is given to, in a guard that throws
function fill(q: unknown[]): void { q[1] = "s"; }
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { fill(p); if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0082: by the computed name of a method that has a parameter of the name
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const m = { [(p[1] = "s") as string](p: number): number { return p; } }; if (typeof p[1] !== "string") return false; } return true; }

//// ok: a method that has a parameter of the name
export function g(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { const m = { read(p: number): number { p = 2; return p; } }; if (typeof p[1] !== "string") return false; } return true; }

//// STC0084: by the loop, in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { for (p[1] of ["s"]) {} if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: by the loop, in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p) => { for (p[1] of ["s"]) {} if (typeof p[1] !== "string") ok = false; }); if (ok) return true; throw new Error("x"); }

//// STC0084: a `filter` that writes the pair
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; if (Object.entries(o).filter((p) => { p[1] = "s"; return typeof p[1] !== "string"; }).length !== 0) throw new Error("x"); }

//// STC0082: in a guard that throws
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; if (Object.entries(o).filter((p) => { p[1] = "s"; return typeof p[1] !== "string"; }).length !== 0) throw new Error("x"); return true; }

//// STC0084: the next pair is written through the array
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p, i, all) => { const n = all[i + 1]; if (n) n[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0084: the next value is written through the array
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.values(o).forEach((e, i, all) => { if (i + 1 < all.length) all[i + 1] = "s"; if (typeof e !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0084: of a `filter`
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; if (Object.values(o).filter((e, i, all) => { if (i + 1 < all.length) all[i + 1] = "s"; return typeof e !== "string"; }).length !== 0) throw new Error("x"); }

//// STC0084: the next name is written through the array
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.keys(o).forEach((k, i, all) => { if (i + 1 < all.length) all[i + 1] = "a"; if (typeof o[k] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0084: through the parameters left
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let ok = true; Object.entries(o).forEach((p: [string, unknown], ...rest: [number, [string, unknown][]]) => { const n = rest[1][rest[0] + 1]; if (n) n[1] = "s"; if (typeof p[1] !== "string") ok = false; }); if (!ok) throw new Error("x"); }

//// STC0082: a loop that writes the pair
export function g(v: unknown): v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) return false; const o = v as Record<string, unknown>; for (const p of Object.entries(o)) { p[1] = "s"; if (typeof p[1] !== "string") return false; } return true; }

//// STC0084: and in an assertion
export function g(v: unknown): asserts v is Record<string, string> { if (!(typeof v === "object" && v !== null && !Array.isArray(v))) throw new Error("x"); const o = v as Record<string, unknown>; let n = 0; for (const p of Object.entries(o)) { p[1] = "s"; if (typeof p[1] !== "string") n++; } if (n > 0) throw new Error("x"); }
"#,
    );
}

/// An element of the type at the end of a list makes no array that is none of the type
/// one, and moves no other (D-1442).
#[test]
fn an_element_added_to_a_list_makes_no_other_array_one_of_the_type() {
    check(
        r#"
//// ok: a flag and a list of a parameter
export function f(v: unknown[], errors: string[]): v is string[] { let ok = true;
  for (const e of v) { if (typeof e !== "string") { ok = false; errors.push("bad"); } }
  return ok; }

//// ok: a list of a parameter
export function f(v: unknown[], errors: string[]): v is string[] { for (const e of v) {
  if (typeof e !== "string") { errors.push("bad"); return false; } } return true; }

//// ok: a list of a parameter, a member
export function f(v: { a: unknown[] }, errors: string[]): v is { a: string[] } {
  if (!v.a.every((e) => typeof e === "string")) { errors.push("bad"); return false; }
  return true; }

//// STC0083: tuple list of a parameter
export function f(v: unknown[], errors: string[]): v is [string] {
  if (v.length === 1 && typeof v[0] === "string") return true; errors.push("bad"); return false; }

//// ok: errors of a parameter, forEach
export function f(v: unknown[], errors: string[]): v is string[] { let ok = true;
  v.forEach((e) => { if (typeof e !== "string") { ok = false; errors.push("bad"); } });
  return ok; }

//// STC0082: errors of a parameter by its length
export function f(v: unknown[], errors: string[]): v is string[] { v.forEach((e) => {
  if (typeof e !== "string") { errors.push("bad"); } }); errors.length = 0;
  return errors.length === 0; }
"#,
    );
}

/// A name of a member tells of the value, and writes it, where no write between gives
/// the value another object there (D-1443; I-1916).
#[test]
fn a_name_of_a_member_tells_of_the_value_while_it_holds_it() {
    check(
        r#"
//// ok: a member by a name of its holder
export function f(v: { u: { a: unknown } }): v is { u: { a: string } } { const u = v.u;
  u.a = "x"; return true; }

//// STC0082: I-1916
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: {
  a: string } } } { const u = v.u; v.u = w; const t = u.t;
  if (typeof t.a !== "string") return false; return true; }

//// ok: I-1916, right
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: {
  a: string } } } { v.u = w; const u = v.u; const t = u.t;
  if (typeof t.a !== "string") return false; return true; }

//// STC0082: I-1916, delete
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; delete (v as { u?: unknown }).u; const t = u.t;
  if (typeof t.a !== "string") return false; return true; }

//// STC0082: holder replaced
export function f(v: { u: { a: unknown } }, w: { a: unknown }): v is { u: { a: string } } {
  const u = v.u; v.u = w; u.a = "x"; return true; }

//// STC0082: holder replaced by an alias
export function f(v: { u: { a: unknown } }, z: { u: { a: unknown } }, w: { a: unknown }): v is {
  u: { a: string } } { const u = v.u; z.u = w; u.a = "x"; return true; }

//// STC0082: holder replaced in a call
function set(z: { u: { a: unknown } }, w: { a: unknown }): void { z.u = w; }
export function f(v: { u: { a: unknown } }, w: { a: unknown }): v is { u: { a: string } } {
  const u = v.u; set(v, w); u.a = "x"; return true; }

//// STC0082: I-1916, destructured
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: {
  a: string } } } { const { u } = v; v.u = w; const { t } = u;
  if (typeof t.a !== "string") return false; return true; }

//// STC0082: I-1916, three names
export function f(v: { u: { t: { a: { b: unknown } } } }, w: { t: { a: { b: unknown } }
  }): v is { u: { t: { a: { b: string } } } } { const u = v.u; v.u = w; const t = u.t;
  const a = t.a; if (typeof a.b !== "string") return false; return true; }

//// ok: I-1916, on another way
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown }
  }, q: string | number): v is { u: { t: { a: string } } } { const u = v.u;
  if (typeof q === "string") { v.u = w; throw new Error("x"); } const t = u.t;
  if (typeof t.a !== "string") return false; return true; }

//// STC0082: replaced past the name, but its member is asked
export function f(v: { u: { t: { a: unknown } } }, w: { u: { t: { a: unknown } } }): v is { u: {
  t: { a: string } } } { const u = v.u; w.u = { t: { a: 5 } }; const t = u.t;
  return typeof t.a === "string"; }

//// ok: a member below the name replaced before it is read
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: {
  a: string } } } { const u = v.u; v.u.t = w.t; const t = u.t; return typeof t.a === "string"; }

//// ok: written wrong by a name, then refused
export function f(v: { u: { a: unknown } }): v is { u: { a: string } } { const u = v.u; u.a = 5;
  if (typeof u.a !== "string") return false; const z = v.u; return typeof z.a === "string"; }
"#,
    );
}

/// A callback that lets through what is none of the type may still refuse what is one
/// (D-1444).
#[test]
fn what_a_callback_says_of_an_element_by_its_false_is_asked_apart() {
    check(
        r#"
//// STC0083: K the value
export function f(v: unknown): v is string[] { if (!Array.isArray(v)) return false;
  if (!v.every((e) => typeof e === "number")) return false; throw new Error(); }

//// STC0083: K2 true too
export function f(v: unknown, q: boolean): v is string[] { if (!Array.isArray(v)) return false;
  if (!v.every((e) => typeof e === "number")) return false;
  if (!v.every((e) => typeof e === "string")) return false; return true; }

//// STC0083: K3 other order
export function f(v: unknown, q: boolean): v is string[] { if (!Array.isArray(v)) return false;
  if (!v.every((e) => typeof e === "string")) return false;
  if (!v.every((e) => typeof e === "number")) return false; return true; }

//// STC0083: K4 q
export function f(v: unknown, q: boolean): v is string[] { if (!Array.isArray(v)) return false;
  if (q) return v.every((e) => typeof e === "string");
  if (!v.every((e) => typeof e === "number")) return false; throw new Error(); }

//// STC0083: K5 unknown[]
export function f(v: unknown[], q: boolean): v is string[] {
  if (!v.every((e) => typeof e === "number")) return false; throw new Error(); }

//// STC0083: K6 no predicate
export function f(v: unknown[], q: boolean): v is string[] {
  if (!v.every((e) => typeof e === "number" && e > 1)) return false; throw new Error(); }

//// STC0083: K7 null
export function f(v: unknown[], q: boolean): v is string[] {
  if (!v.every((e) => e === null)) return false; throw new Error(); }

//// STC0083: K8 number[]
export function f(v: unknown[], q: boolean): v is number[] {
  if (!v.every((e) => typeof e === "string")) return false; throw new Error(); }

//// STC0083: K9 written
export function f(v: unknown[], q: boolean): v is string[] {
  if (!v.every((e): boolean => typeof e === "number")) return false; throw new Error(); }
"#,
    );
}

/// The writes of a `finally` count on each way through it (I-900).
#[test]
fn a_write_of_a_finally_counts_past_it() {
    check(
        r#"
//// ok: finally, right value, throws
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { try {
  if (typeof v.a !== "string") throw new Error("x"); } finally { w.a = "x"; } return true; }

//// ok: finally, right value, true within
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { try {
  if (typeof v.a !== "string") throw new Error("x"); return true; } finally { w.a = "x"; } }

//// STC0083: finally, false within
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { try {
  if (typeof v.a !== "string") return false; return true; } finally { w.a = "x"; } }

//// STC0082: finally, wrong value
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { try {
  if (typeof v.a !== "string") throw new Error("x"); } finally { w.a = 5; } return true; }

//// ok: finally, wrong value, false after
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { try { w.a = 1; }
  finally { w.a = 5; } if (typeof v.a !== "string") return false; return true; }

//// STC0082: finally, another type (I-900)
export function f(v: { a: unknown }, w: { a: number }): v is { a: string } { try {
  if (typeof v.a !== "string") return false; } finally { w.a = 5; } return true; }

//// ok: finally of a list of the function
export function f(v: { a: unknown }, log: string[]): v is { a: string } { try {
  if (typeof v.a !== "string") return false; } finally { log.push("done"); } return true; }

//// ok: finally of a list, of an array guard
export function f(v: unknown[], log: string[]): v is string[] { try {
  for (const e of v) if (typeof e !== "string") return false; } finally { log.push("done"); }
  return true; }

//// ok: a flag past the finally
export function f(v: { a: unknown }, w: { b: number }): v is { a: string } { let ok = false;
  try { ok = typeof v.a === "string"; } finally { w.b = 5; } return ok; }

//// ok: for of a member, right values
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } {
  if (typeof v.a !== "string") throw new Error("x"); for (w.a of ["y", "z"]) { } return true; }

//// STC0082: for of a member, last wrong
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } {
  if (typeof v.a !== "string") throw new Error("x"); for (w.a of ["y", 1]) { } return true; }
"#,
    );
}

/// `(ok) = true`, `n! = 0` and `[(i)] = [1]` assign the name (D-1438 to D-1440).
#[test]
fn a_name_assigned_in_parentheses_or_with_a_mark_is_assigned() {
    check(
        r#"
//// STC0082: count reset
export function a(v: unknown): v is string {
  let bad = 0; if (typeof v !== "string") bad++; (bad) = 0; return bad === 0; }

//// STC0082: index start
export function b(v: unknown[]): v is string[] {
  let i = 0; (i) = 1; while (i < v.length) { if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// STC0082: second step
export function c(v: unknown[]): v is string[] {
  for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; (i)++; }
  return true; }

//// STC0082: flag of a forEach
export function d(v: unknown[]): v is string[] {
  let ok = true; v.forEach((e) => { if (typeof e !== "string") ok = false; }); (ok) = true;
  return ok; }

//// STC0082: index start, !
export function e(v: unknown[]): v is string[] {
  let i = 0; i! = 1; while (i < v.length) { if (typeof v[i] !== "string") return false; i++; }
  return true; }

//// ok: a step in parentheses
export function f(v: unknown[]): v is string[] {
  for (let i = 0; i < v.length; ++(i)) { if (typeof v[i] !== "string") return false; }
  return true; }

//// ok: a step in parentheses, past
export function f(v: unknown[]): v is string[] {
  for (let i = 0; i < v.length; (i) += 1) { if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: flag, by a name
export function f(v: unknown): v is string {
  let ok = typeof v === "string"; (ok) = true; return ok; }

//// STC0082: flag, pattern
export function f(v: unknown): v is string {
  let ok = typeof v === "string"; [(ok)] = [true]; return ok; }

//// STC0082: flag, or
export function f(v: unknown): v is string {
  let ok = typeof v === "string"; (ok) ||= true; return ok; }

//// STC0082: flag, loop
export function f(v: unknown): v is string {
  let ok = typeof v === "string"; for ((ok) of [true]) { } return ok; }

//// ok: flag in parentheses
export function f(v: unknown): v is string {
  let ok = true; if (typeof v !== "string") (ok) = false; return ok; }

//// ok: count in parentheses
export function f(v: unknown): v is string {
  let n = 0; if (typeof v !== "string") (n)++; return n === 0; }

//// ok: flag of a forEach in parentheses
export function f(v: unknown[]): v is string[] {
  let ok = true; v.forEach((e) => { if (typeof e !== "string") (ok) = false; }); return ok; }

//// STC0082: past, two steps
export function f(v: unknown[]): v is string[] {
  let i = v.length; while (i > 0) { (i)--; i--; if (typeof v[i] !== "string") return false; }
  return true; }

//// STC0082: down, a step before the loop
export function f(v: unknown[]): v is string[] {
  let i = v.length - 1; (i)--;
  while (i >= 0) { if (typeof v[i] !== "string") return false; i--; } return true; }

//// STC0082: index start, pattern
export function f(v: unknown[]): v is string[] {
  let i = 0; [(i)] = [1];
  while (i < v.length) { if (typeof v[i] !== "string") return false; i++; } return true; }

//// STC0082: index start, object pattern
export function f(v: unknown[]): v is string[] {
  let i = 0; ({ a: (i) } = { a: 1 });
  while (i < v.length) { if (typeof v[i] !== "string") return false; i++; } return true; }

//// STC0082: flag !, true
export function f(v: unknown): v is string {
  let ok = typeof v === "string"; ok! = true; return ok; }

//// STC0082: count !, reset
export function f(v: unknown): v is string {
  let n = 0; if (typeof v !== "string") n++; n! = 0; return n === 0; }

//// STC0082: count !, reset in a forEach
export function f(v: unknown[]): v is string[] {
  let n = 0; v.forEach((e) => { if (typeof e !== "string") n++; });
  [1].forEach(() => { n! = 0; }); return n === 0; }

//// STC0082: flag !, a function
export function f(v: unknown[]): v is string[] {
  let ok = true; const g = () => { ok! = true; };
  for (const e of v) { if (typeof e !== "string") ok = false; } g(); return ok; }

//// STC0082: count !, two steps
export function f(v: unknown[]): v is string[] {
  let i = 0; while (i < v.length) { if (typeof v[i] !== "string") return false; i++; i!++; }
  return true; }

//// STC0082: count !, a function
export function f(v: unknown[]): v is string[] {
  let i = 0; const g = () => { i!++; };
  while (i < v.length) { if (typeof v[i] !== "string") return false; g(); i++; } return true; }

//// STC0082: satisfies
export function f(v: unknown): v is string {
  let n = 0; if (typeof v !== "string") n++; (n satisfies number) = 0; return n === 0; }

//// STC0082: satisfies, a function
export function f(v: unknown): v is string {
  let n = 0; const g = () => { (n satisfies number) = 0; }; if (typeof v !== "string") n++; g();
  return n === 0; }

//// STC0082: loop target !
export function f(v: unknown): v is string {
  let n = 0; if (typeof v !== "string") n++; for (n! of [0]) { } return n === 0; }

//// STC0082: length !
export function f(v: unknown): v is string {
  const errors: string[] = []; if (typeof v !== "string") errors.push("x"); errors!.length = 0;
  return errors.length === 0; }

//// STC0082: length ! 2
export function f(v: unknown): v is string {
  const errors: string[] = []; if (typeof v !== "string") errors.push("x"); errors.length! = 0;
  return errors.length === 0; }
"#,
    );
}

/// Past a write of a member whose type is not comparable with the name's, and past a
/// method of a `Set` or a `Map`, a test by the name is one of the value (D-1443).
#[test]
fn a_name_of_a_member_is_kept_past_what_cannot_replace_it() {
    check(
        r#"
//// ok: a Set read
export function f(v: { kind: string; u: { t: { a: unknown } } }, kinds: Set<string>): v is { kind: string; u: { t: { a: string } } } {
  const u = v.u; if (!kinds.has(v.kind)) throw new Error("kind"); const t = u.t;
  return typeof t.a === "string"; }

//// ok: a Set read, destructured
export function f(v: { kind: string; u: { t: { a: unknown } } }, kinds: Set<string>): v is { kind: string; u: { t: { a: string } } } {
  const { u, kind } = v; if (!kinds.has(kind)) throw new Error("kind"); const { t } = u;
  return typeof t.a === "string"; }

//// ok: another by its type
export function f(v: { u: { t: { a: unknown } } }, c: { u: number }): v is { u: { t: { a: string } } } {
  const u = v.u; c.u = 1; const t = u.t; return typeof t.a === "string"; }

//// ok: s.add
export function f(v: { u: { t: { a: unknown } } }, s: Set<string>): v is { u: { t: { a: string } } } {
  const u = v.u; s.add("x"); const t = u.t; return typeof t.a === "string"; }

//// ok: m.set
export function f(v: { u: { t: { a: unknown } } }, s: Map<string, number>): v is { u: { t: { a: string } } } {
  const u = v.u; s.set("x", 1); const t = u.t; return typeof t.a === "string"; }

//// STC0082: record of numbers, which may hide another member (I-2156)
export function f(v: { u: { t: { a: unknown } } }, r: Record<string, number>, k: string): v is { u: { t: { a: string } } } {
  const u = v.u; r[k] = 1; const t = u.t; return typeof t.a === "string"; }

//// ok: class field
class K { u: number = 0; set(n: number): void { this.u = n; } }
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const c = new K(); const u = v.u; c.set(5); const t = u.t; return typeof t.a === "string"; }

//// STC0082: a call of a parameter
export function f(v: { u: { t: { a: unknown } } }, log: (s: string) => void): v is { u: { t: { a: string } } } {
  const u = v.u; log("x"); const t = u.t; return typeof t.a === "string"; }

//// STC0082: right by types, one object twice
export function f(v: { u: { t: { a: unknown } } }, w: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; w.u = { t: { a: 5 } }; const t = u.t; return typeof t.a === "string"; }

//// ok: tested before the call, then a Set read
export function f(v: { u: { t: { a: unknown } } }, s: Set<string>): v is { u: { t: { a: string } } } {
  if (typeof v.u.t.a !== "string") return false; s.has("x"); return true; }

//// STC0082: tested before c.u = 1 (I-900)
export function f(v: { u: { t: { a: unknown } } }, c: { u: number }): v is { u: { t: { a: string } } } {
  if (typeof v.u.t.a !== "string") return false; c.u = 1; return true; }

//// STC0082: another object type, which one object may be of too (I-2156)
export function f(v: { u: { t: { a: unknown } } }, c: { u: { q: number } }): v is { u: { t: { a: string } } } {
  const u = v.u; c.u = { q: 1 }; const t = u.t; return typeof t.a === "string"; }

//// STC0082: a type parameter
function set<T>(c: { u: T }, x: T): void { c.u = x; }
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; set(v, { t: { a: 5 } }); const t = u.t; return typeof t.a === "string"; }

//// STC0082: a type parameter within
function set<T>(c: { u: { t: T } }, x: T): void { c.u = { t: x }; }
export function f(v: { u: { t: { a: string | number } } }): v is { u: { t: { a: string } } } {
  const u = v.u; set(v, { a: 5 }); const t = u.t; return typeof t.a === "string"; }

//// STC0082: a wider one, which a test of an `unknown` gives (I-2156)
export function f(v: { u: { t: { a: unknown } } }, c: { u: unknown }): v is { u: { t: { a: string } } } {
  const u = v.u; c.u = 1; const t = u.t; return typeof t.a === "string"; }

//// STC0082: through a cast
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; (v as unknown as { u: number }).u = 1; const t = u.t;
  return typeof t.a === "string"; }

//// STC0082: of a generic guard
export function f<T>(v: { u: { t: T } }, c: { u: { t: T } }, x: T): v is { u: { t: T & string } } {
  const u = v.u; c.u = { t: x }; const t = u.t; return typeof t === "string"; }

//// ok: of a generic guard, unwritten
export function f<T>(v: { u: { t: T } }): v is { u: { t: T & string } } {
  const u = v.u; const t = u.t; return typeof t === "string"; }

//// ok: a helper that asks a Set
function known(s: Set<string>, k: string): boolean { return s.has(k); }
export function f(v: { kind: string; u: { t: { a: unknown } } }, kinds: Set<string>): v is { kind: string; u: { t: { a: string } } } {
  const u = v.u; if (!known(kinds, v.kind)) throw new Error("kind"); const t = u.t;
  return typeof t.a === "string"; }

//// STC0082: a Map's forEach
export function f(v: { u: { t: { a: unknown } } }, m: Map<string, number>, w: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; m.forEach(() => { w.u = { t: { a: 5 } }; }); const t = u.t;
  return typeof t.a === "string"; }
"#,
    );
}

/// What refuses a row refuses the array of it (D-1444).
#[test]
fn the_rows_of_an_array_are_asked_by_both_outcomes() {
    check(
        r#"
//// ok: every in for-of
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { if (!r.every((e) => typeof e === "string")) return false; } return true; }

//// ok: every in for-of, throw
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { if (!r.every((e) => typeof e === "string")) throw new Error(); }
  return true; }

//// ok: forEach flag inner
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { let ok = true; r.forEach((e) => { if (typeof e !== "string") ok = false; }); if (!ok) return false; }
  return true; }

//// ok: count
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { let n = 0; r.forEach((e) => { if (typeof e !== "string") n++; }); if (n > 0) return false; }
  return true; }

//// ok: filter named
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { const bad = r.filter((e) => typeof e !== "string"); if (bad.length > 0) return false; }
  return true; }

//// ok: filter
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { if (r.filter((e) => typeof e !== "string").length > 0) return false; }
  return true; }

//// ok: inner for of
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { for (const e of r) { if (typeof e !== "string") return false; } }
  return true; }

//// ok: member in for-of
export function f(v: { xs: unknown[] }[]): v is { xs: string[] }[] {
  for (const r of v) { if (!r.xs.every((e) => typeof e === "string")) return false; }
  return true; }

//// ok: index
export function f(v: unknown[][]): v is string[][] {
  for (let i = 0; i < v.length; i++) { const r = v[i]!; if (!r.every((e) => typeof e === "string")) return false; }
  return true; }

//// STC0083: too narrow
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { if (!r.every((e) => typeof e === "string" && e !== "x")) return false; }
  return true; }

//// STC0083: written since
export function f(v: unknown[][]): v is string[][] {
  for (const r of v) { if (!r.every((e) => typeof e === "string")) { r.length = 0; return false; } }
  return true; }

//// ok: every in every, block
export function f(v: unknown[][]): v is string[][] {
  return v.every((r) => { if (!r.every((e) => typeof e === "string")) return false; return true; }); }

//// ok: a flag by a flag of the row
export function f(v: unknown[][]): v is string[][] {
  let ok = true;
  v.forEach((r) => { let bad = false; r.forEach((e) => { if (typeof e !== "string") bad = true; });
    if (bad) ok = false; });
  return ok; }
"#,
    );
}

/// What is left open is what the message names, whichever name keeps the outcome.
#[test]
fn the_member_that_no_test_shows_is_named() {
    let open = |body: &str, ty: &str, text: &str| {
        let source = format!("export function f(v: {ty} {{\n{body}\n}}\n");
        let (_, found) = common::typecheck_to_typed_ast(&source, submilli_front_end::FileId(4));
        let messages: Vec<&str> = found.iter().map(|one| one.message.as_str()).collect();
        assert!(
            matches!(messages[..], [message] if message.ends_with(text)),
            "{text}\n{source}\n{messages:#?}"
        );
    };
    let two = "{ a: unknown; b: unknown }): v is { a: string; b: number }";
    let rows = "{ a: unknown; b: unknown }[]): v is { a: string; b: number }[]";
    let b = "whose `v.b` no test shows to be `number`";
    open(
        "const errors: string[] = [];\nif (typeof v.a !== \"string\") errors.push(\"a\");\nreturn errors.length === 0;",
        two,
        b,
    );
    open(
        "let n = 0;\nif (typeof v.a !== \"string\") n++;\nif (n > 0) return false;\nreturn true;",
        two,
        b,
    );
    open(
        "let ok = true;\nif (typeof v.a !== \"string\") ok = false;\nreturn ok;",
        two,
        b,
    );
    open(
        "let ok = true;\nfor (const e of v) { if (typeof e.a !== \"string\") ok = false; }\nreturn ok;",
        rows,
        "whose `e.b` no test shows to be `number`",
    );
    open(
        "let i = 0;\nwhile (i < v.length) { if (typeof v[i]!.a !== \"string\") return false; i++; }\nreturn true;",
        rows,
        "whose `v[i].b` no test shows to be `number`",
    );
    // (A write past the test, and one that may replace what a name is read from.)
    open(
        "let ok = true;\nif (typeof v.a !== \"string\" || typeof v.b !== \"number\") ok = false;\nv.a = 1;\nreturn ok;",
        two,
        "as `v.a = 1` may write a member it tested",
    );
    open(
        "const u = v.u;\nlog();\nconst t = u.t;\nreturn typeof t.a === \"string\";",
        "{ u: { t: { a: unknown } } }, log: () => void): v is { u: { t: { a: string } } }",
        "as `log()` may write a member it tested",
    );
}

/// What is written by a name of a member is written on the value only where no write
/// of a member of that name, of whatever type, and no call that is not followed is
/// between: the types tell nothing past an `unknown` or a cast (D-1443).
#[test]
fn a_member_written_by_a_name_is_not_the_values_past_any_write_of_its_name() {
    const TYPES: &str = r#"
type V = { u: { t: { a: unknown } } };
function put(o: unknown): void { if (typeof o === "object" && o !== null && "u" in o) { o.u = 1; } }
function set(o: Record<string, unknown>): void { o.u = 1; }
function count(o: { u: number }): void { o.u = 1; }
"#;
    let mut programs = String::new();
    let mut program = |verdict: &str, more: &str, body: String| {
        let _ = writeln!(
            programs,
            "//// {verdict}: {body}{TYPES}export function f(v: V{more}): v is {{ u: {{ t: {{ a: string }} }} }} {{\n  {body} return true; }}\n"
        );
    };
    for (more, write) in [
        ("", "put(v);"),
        ("", "set(v as Record<string, unknown>);"),
        ("", "count(v as unknown as { u: number });"),
        (
            "",
            "const w: unknown = v; if (typeof w === \"object\" && w !== null && \"u\" in w) { w.u = 1; }",
        ),
        (", s: Set<string>", "s.has(\"x\");"),
        (", c: { u: { q: number } }", "c.u = { q: 1 };"),
        (", c: { u: number }", "c.u = 1;"),
        (", log: () => void", "log();"),
    ] {
        // (A `Set` of a script writes no `u`.)
        let past = if write.starts_with("s.has") {
            "ok"
        } else {
            "STC0082"
        };
        for (verdict, body) in [
            (
                past,
                format!("const u = v.u; {write} const t = u.t; t.a = \"x\";"),
            ),
            (
                past,
                format!("const u = v.u; const t = u.t; {write} t.a = \"x\";"),
            ),
            (
                past,
                format!("const u = v.u; {write} u.t = {{ a: \"x\" }};"),
            ),
            (
                past,
                format!("const u = v.u; const t = u.t; t.a = \"x\"; {write}"),
            ),
            (
                "ok",
                format!("{write} const u = v.u; const t = u.t; t.a = \"x\";"),
            ),
        ] {
            program(verdict, more, body);
        }
    }
    program(
        "ok",
        ", c: { z: number }",
        "const u = v.u; c.z = 1; const t = u.t; t.a = \"x\";".to_string(),
    );
    check(&programs);
}

/// What is not followed past a bound of the proof's own is an error: a `forEach` nine
/// deep, a length by a fourth name; and a right guard past the steps is told of these,
/// not that its `false` hides a value. An `every` past them tells what its `true` does.
#[test]
fn the_bounds_of_the_outcomes_are_errors() {
    let nested = |depth: usize| {
        let calls = lines(depth, &|at| {
            let array = if at == 0 {
                "v".to_string()
            } else {
                format!("e{}", at - 1)
            };
            let tested = if at + 1 == depth {
                format!("typeof e{at} !== \"string\"")
            } else {
                format!("!Array.isArray(e{at})")
            };
            format!("  {array}.forEach((e{at}) => {{ if ({tested}) {{ ok = false; return; }}")
        });
        format!(
            "export function f(v: unknown): v is string{} {{\n  if (!Array.isArray(v)) return false;\n  let ok = true;\n{calls}  {}\n  return ok;\n}}\n",
            "[]".repeat(depth),
            "});".repeat(depth)
        )
    };
    let named = |names: usize| {
        let lengths = lines(names, &|at| match at {
            0 => "  const n0 = v.length;".to_string(),
            _ => format!("  const n{at} = n{};", at - 1),
        });
        format!(
            "export function f(v: unknown[]): v is string[] {{\n{lengths}  for (let i = 0; i < n{}; i++) {{ if (typeof v[i] !== \"string\") return false; }}\n  return true;\n}}\n",
            names - 1
        )
    };
    check(&format!(
        "//// ok: eight deep\n{}\n//// STC0082: nine deep\n{}\n//// ok: three names\n{}\n//// STC0082: four names\n{}",
        nested(8),
        nested(9),
        named(3),
        named(4)
    ));
    let types = |ty: &str| lines(300, &|at| format!("  a{at}: {ty};"));
    check(&format!(
        "//// ok: an every past the steps\nexport function f(v: {{\n{}}}[]): v is {{\n{}}}[] {{\n  if (!v.every((e) => {{\n    let ok = true;\n{}    return ok;\n  }})) throw new Error(\"x\");\n  return true;\n}}\n",
        types("unknown"),
        types("string"),
        lines(300, &|at| format!(
            "    if (typeof e.a{at} !== \"string\") ok = false;"
        ))
    ));
    let count = format!(
        "export function f(v: unknown): v is {{\n{}}} {{\n  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n  let n = 0;\n{}  return n === 0;\n}}\n",
        lines(400, &|at| format!("  a{at}: string;")),
        lines(400, &|at| format!(
            "  if (typeof o.a{at} !== \"string\") n++;"
        ))
    );
    let (_, found) = common::typecheck_to_typed_ast(&count, submilli_front_end::FileId(4));
    assert!(
        matches!(&found[..], [one] if one.message.ends_with(
            "the function's body tests more members of the value than one check follows"
        )),
        "{found:#?}"
    );
}

/// `count` lines, each `line` of its index.
fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, index| {
        let _ = writeln!(all, "{}", line(index));
        all
    })
}

/// Many of each form in one guard are followed within its steps, and what is not
/// is an error, with no wait.
#[test]
#[expect(clippy::too_many_lines, reason = "a table of generated programs")]
fn the_outcomes_of_large_guards_are_followed_in_bounded_time() {
    const OBJECT: &str = "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n";
    let members = |count: usize, ty: &str| lines(count, &|at| format!("  a{at}: {ty};"));
    let of_object = |count: usize, start: &str, test: &dyn Fn(usize) -> String, end: &str| {
        format!(
            "export function f(v: unknown): v is {{\n{}}} {{\n{OBJECT}  {start}\n{}  {end}\n}}\n",
            members(count, "string"),
            lines(count, test)
        )
    };
    let of_arrays = |count: usize, start: &str, test: &dyn Fn(usize) -> String, end: &str| {
        format!(
            "export function f(v: {{\n{}}}): v is {{\n{}}} {{\n  {start}\n{}  {end}\n}}\n",
            members(count, "unknown[]"),
            members(count, "string[]"),
            lines(count, test)
        )
    };
    let programs = [
        (
            "ok: errors of members",
            of_object(
                120,
                "const errors: string[] = [];",
                &|at| format!("  if (typeof o.a{at} !== \"string\") errors.push(\"a{at}\");"),
                "return errors.length === 0;",
            ),
        ),
        (
            "ok: a count of members",
            of_object(
                120,
                "let n = 0;",
                &|at| format!("  if (typeof o.a{at} !== \"string\") n++;"),
                "return n === 0;",
            ),
        ),
        (
            "ok: a flag asked again",
            of_object(
                70,
                "let ok = true;",
                &|at| format!("  if (ok) ok = typeof o.a{at} === \"string\";"),
                "return ok;",
            ),
        ),
        (
            "STC0082: a flag asked again, past the steps",
            of_object(
                400,
                "let ok = true;",
                &|at| format!("  if (ok) ok = typeof o.a{at} === \"string\";"),
                "return ok;",
            ),
        ),
        (
            "ok: each member by a `forEach`",
            of_arrays(
                80,
                "let ok = true;",
                &|at| {
                    format!(
                        "  v.a{at}.forEach((e) => {{ if (typeof e !== \"string\") ok = false; }});"
                    )
                },
                "return ok;",
            ),
        ),
        (
            "ok: each member by a `filter`",
            of_arrays(
                80,
                "",
                &|at| {
                    format!(
                        "  const b{at} = v.a{at}.filter((e) => typeof e !== \"string\");\n  if (b{at}.length > 0) return false;"
                    )
                },
                "return true;",
            ),
        ),
        (
            "ok: each member by a `while`",
            of_arrays(
                50,
                "let ok = true;",
                &|at| {
                    format!(
                        "  let i{at} = 0;\n  while (ok && i{at} < v.a{at}.length) {{ if (typeof v.a{at}[i{at}] !== \"string\") ok = false; i{at}++; }}"
                    )
                },
                "return ok;",
            ),
        ),
        (
            "ok: many steps of one index",
            format!(
                "export function f(v: unknown[], q: number): v is string[] {{\n  let i = 0;\n  while (i < v.length) {{\n    if (typeof v[i] !== \"string\") return false;\n{}    i++;\n  }}\n  return true;\n}}\n",
                lines(600, &|at| format!(
                    "    if (q === {at}) {{ i++; continue; }}"
                ))
            ),
        ),
        (
            "ok: names of names among writes",
            format!(
                "export function f(v: {{ u: {{ t: {{ a: unknown }} }} }}, w: {{ a: number }}): v is {{ u: {{ t: {{ a: string }} }} }} {{\n  const u = v.u;\n{}  const z = u.t;\n  return typeof z.a === \"string\";\n}}\n",
                lines(1_000, &|at| format!("  const t{at} = u.t; w.a = {at};"))
            ),
        ),
        (
            "ok: writes by a name of a member",
            format!(
                "export function f(v: {{ u: {{ a: unknown }} }}): v is {{ u: {{ a: string }} }} {{\n  const u = v.u;\n{}  return true;\n}}\n",
                lines(1_000, &|at| format!("  u.a = \"x{at}\";"))
            ),
        ),
        (
            "STC0082: many elements added in a turn",
            format!(
                "export function f(v: unknown[], errors: string[]): v is string[] {{\n  let ok = true;\n  for (const e of v) {{\n    if (typeof e !== \"string\") ok = false;\n{}  }}\n  return ok;\n}}\n",
                lines(300, &|at| format!(
                    "    if (e === {at}) errors.push(\"{at}\");"
                ))
            ),
        ),
        (
            "ok: a pair read many times",
            format!(
                "export function f(v: unknown): v is Record<string, string> {{\n{OBJECT}  for (const p of Object.entries(o)) {{\n{}    if (typeof p[1] !== \"string\") return false;\n  }}\n  return true;\n}}\n",
                lines(200, &|at| format!(
                    "    const [k{at}, e{at}] = p; if (typeof e{at} !== \"string\") return false;"
                ))
            ),
        ),
        (
            "ok: a pair given to a guard many times",
            format!(
                "function isPair(p: [string, unknown]): p is [string, string] {{ return typeof p[1] === \"string\"; }}\nexport function f(v: unknown): v is Record<string, string> {{\n{OBJECT}  for (const p of Object.entries(o)) {{\n{}  }}\n  return true;\n}}\n",
                lines(200, &|_| "    if (!isPair(p)) return false;".to_string())
            ),
        ),
        (
            "STC0082: a pair given on past the functions that are followed",
            format!(
                "function g0(p: [string, unknown]): p is [string, string] {{ return typeof p[1] === \"string\"; }}\n{}export function f(v: unknown): v is Record<string, string> {{\n{OBJECT}  return Object.entries(o).every((p) => g400(p));\n}}\n",
                lines(400, &|at| format!(
                    "function g{}(p: [string, unknown]): p is [string, string] {{ return g{at}(p); }}",
                    at + 1
                ))
            ),
        ),
    ];
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// {what}\n{source}"));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            started.elapsed()
        );
    }
    // Each within another.
    let depth = 7;
    let tests = lines(depth, &|at| {
        let array = if at == 0 {
            "v".to_string()
        } else {
            format!("e{}", at - 1)
        };
        let tested = if at + 1 == depth {
            format!("typeof e{at} !== \"string\"")
        } else {
            format!("!Array.isArray(e{at})")
        };
        format!("  {array}.forEach((e{at}) => {{ if ({tested}) {{ errors.push(\"x\"); return; }}")
    });
    check(&format!(
        "//// ok: a `forEach` within another\nexport function f(v: unknown): v is string{} {{\n  if (!Array.isArray(v)) return false;\n  const errors: string[] = [];\n{tests}  {}\n  return errors.length === 0;\n}}\n",
        "[]".repeat(depth),
        "});".repeat(depth)
    ));
}
