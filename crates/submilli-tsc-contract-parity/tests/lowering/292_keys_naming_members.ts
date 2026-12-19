// result: 0
// An element by a key whose values may name a member as well as an
// element (INT-033, I-167): JavaScript reads the property of the key's
// name, so the key's name is tested and the member or the element read,
// on every route by index.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum L { N = "length", Z = "0" }
type KK = keyof { length: number; 0: number };
function arr(xs: number[], k: "length" | 0): number { return xs[k]; }
// (PRF-021, D-935) generic-limits: the tuple is read by the key through the
// array type it is held at.
function tup(t: [number, string], k: "length" | 0): number | string { const xs: (number | string)[] = t; return xs[k]; }
function str(s: string, k: "length" | 0): number | string { return s[k]; }
function names(xs: readonly number[], k: "0" | "1" | "length"): number { return xs[k]; }
function en(xs: number[], k: L): number { return xs[k]; }
function kk(xs: number[], k: KK): number { return xs[k]; }
function tpl(xs: number[], k: `${number}` | "length"): number | undefined { return xs[k]; }
function bound<T extends number[]>(x: T, k: "length" | 0): number { return x[k]; }
function one(x: number[] | string[], k: "length" | 0): number | string { return x[k]; }
function two(x: number[] | string, k: "length" | 0): number | string { return x[k]; }
function part(x: number[] & { extra?: number }, k: "length" | 0): number { return x[k]; }
function bytes(b: Uint8Array, k: "length" | "byteLength" | 1): number { return b[k]; }
function gbytes<T extends Uint8Array>(b: T, k: "length" | 1): number { return b[k]; }
function gun<T extends Uint8Array>(b: T | string, i: number): number | string { return b[i]; }
function obj(x: string | { length: number; 0: string }, k: "length" | 0): number | string { return x[k]; }
function gkey<K extends "length" | 0>(xs: number[], k: K): number { return xs[k]; }
function match(m: RegExpMatchArray, k: "index" | "input"): number | string | undefined { return m[k]; }
let order = "";
function rec(xs: number[]): number[] { order = order.concat("r"); return xs; }
function key(k: "length" | 0): "length" | 0 { order = order.concat("k"); return k; }
function main(): number {
  check(arr([5, 6, 7], "length") === 3, 1);
  check(arr([5, 6, 7], 0) === 5, 2);
  check(tup([5, "a"], "length") === 2 && tup([5, "a"], 0) === 5, 3);
  check(str("abc", "length") === 3 && str("abc", 0) === "a", 4);
  check(names([4, 5], "length") === 2 && names([4, 5], "1") === 5, 5);
  check(en([5, 6, 7], L.N) === 3 && en([5, 6, 7], L.Z) === 5, 6);
  check(kk([8, 9], "length") === 2 && kk([8, 9], 0) === 8, 7);
  check(tpl([8, 9], "length") === 2 && tpl([8, 9], "1") === 9, 8);
  check(bound([1, 2, 3, 4], "length") === 4 && bound([1, 2], 0) === 1, 9);
  check(one([1, 2], "length") === 2 && one(["a"], 0) === "a", 10);
  check(two([1, 2], "length") === 2 && two("xyz", "length") === 3, 11);
  check(two("xyz", 0) === "x" && two([4], 0) === 4, 12);
  check(part([4, 5], "length") === 2 && part([4, 5], 0) === 4, 13);
  const b = new Uint8Array(3);
  b[1] = 9;
  check(bytes(b, "length") === 3 && bytes(b, "byteLength") === 3 && bytes(b, 1) === 9, 14);
  check(gbytes(b, "length") === 3 && gbytes(b, 1) === 9, 17);
  check(gun(b, 1) === 9 && gun("xy", 1) === "y", 18);
  check(obj({ length: 4, 0: "z" }, "length") === 4 && obj({ length: 4, 0: "z" }, 0) === "z", 19);
  check(obj("pq", 0) === "p", 20);
  check(gkey([4, 5], "length") === 2 && gkey([4, 5], 0) === 4, 21);
  const m = "ab".match(new RegExp("b"))!;
  check(match(m, "index") === 1 && match(m, "input") === "ab", 15);
  check(arr(rec([1]), key("length")) === 1 && order === "rk", 16);
  return failed;
}
