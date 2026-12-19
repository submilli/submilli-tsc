// result: 0
// A pattern's defaulted reads by index of a value that may be a primitive
// or whose values read elements in more than one way or through a bound
// (INT-061, D-390): a string's element by a key of no literal type, a
// numeric name of a `string | string[]`, a key or a numeric name of a
// `T extends number[]`, a key of an object type a string is a value of; a
// default of a read through an index signature that the value decides; a
// key that may name a member of a value read by index (D-391), a generic
// one by its constraint; a numeric name of an object type a string is a
// value of, and an element of a `string | Uint8Array` (D-394); and
// I-290's generic-call form (D-392). In binding and assignment patterns.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function strings(s: string, i: number): string {
  const { [i]: c = "z" } = s;
  let d = "";
  ({ [i]: d = "y" } = s);
  return c + d;
}
function bound<T extends number[]>(t: T, i: number): string {
  const { [i]: c = 9 } = t;
  const { "0": z = 1 } = t;
  return `${c}${z}`;
}
function unions(w: string | string[]): string {
  const { "0": z = "d" } = w;
  return z;
}
// (PRF-020, D-933: the index signature is readonly, O-22 rejects a string
// at a writable one.)
function holders(o: { readonly [n: number]: string }, i: number): string {
  const { [i]: c = "d" } = o;
  let e = "";
  ({ [i]: e = "e" } = o);
  return c + e;
}
function decided(v: string | Record<string, number>): string {
  const { length = 1 } = v;
  let n: number = 0;
  ({ length: n = 2 } = v);
  return `${length}${n}`;
}
function members(xs: string[], k: "length" | "0", w: string | string[], j: "length" | 1): string {
  const { [k]: v } = xs;
  const { [k]: d = 7 } = xs;
  const { [j]: e = "e" } = w;
  let x: string | number = 0;
  ({ [k]: x } = xs);
  return `${v}${d}${e}${x}`;
}
function mixed(xs: number[], k: "length" | number, s: string): string {
  const { [k]: v = 9 } = xs;
  const { [k]: c = "q" } = s;
  return `${v}${c}`;
}
function id<T>(x: T): T {
  return x;
}
function circular(xs: number[]): number {
  const [a, d = a + 1] = id(xs);
  return d;
}
// (PRF-020, D-933: the index signature is readonly, as `holders`'.)
function holderName(o: { readonly [n: number]: string }): string {
  const { 2: c = "C" } = o;
  let d = "";
  ({ 2: d = "D" } = o);
  return c + d;
}
function typed(v: string | Uint8Array, i: number): string {
  const { [i]: c = 7 } = v;
  return String(c);
}
function genericKey<K extends "length" | "0">(xs: string[], k: K): string {
  const { [k]: v } = xs;
  return String(v);
}
function bytes(t: Uint8Array, i: number): string {
  const { [i]: c = 9 } = t;
  let d = 0;
  ({ [i]: d = 8 } = t);
  return `${c}${d}`;
}
function main(): number {
  check(strings("ab", 0) + strings("ab", 1) + strings("ab", 2) + strings("ab", 1.5) + strings("ab", -1) === "aabbzyzyzy", 1);
  check(bound([], 0) + bound([4, 5], 1) === "9154", 2);
  check(unions("") + unions("ab") + unions([]) + unions(["q"]) === "dadq", 3);
  check(holders({ 0: "a" }, 0) + holders({ 0: "a" }, 1) + holders("xy", 1) + holders("xy", 3) === "aadeyyde", 4);
  check(decided("xyz") + decided({ length: 5 }) + decided({ bar: 2 }) === "335512", 5);
  check(members(["a", "b"], "length", "pq", "length") + members(["a", "b"], "0", ["r"], 1) + members(["z"], "0", "s", 1) === "2222aaeazzez", 6);
  check(mixed([4, 5], "length", "ab") + mixed([4, 5], 1, "ab") + mixed([4, 5], 1.5, "ab") === "225b9q", 7);
  check(circular([1]) + circular([1, 5]) === 7, 8);
  check(holderName("abc") + holderName("a") + holderName({}) + holderName({ 2: "x" }) === "ccCDCDxx", 9);
  check(typed("ab", 1) + typed(new Uint8Array([4]), 0) + typed(new Uint8Array([4]), 3) === "b47", 10);
  check(genericKey(["a"], "length") + genericKey(["a"], "0") === "1a", 11);
  check(bytes(new Uint8Array([1, 2]), 5) + bytes(new Uint8Array([1, 2]), 1) === "9822", 12);
  return failed;
}
