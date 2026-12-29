// result: 0
// Calls by a key of several names that name methods and fields' functions
// (INT-085, D-507, I-413), and of a key of a type parameter (I-400): the
// receiver held, then the key, then each field's function where the key
// names it, then the arguments; each name's member called with the
// receiver as `this`. A `?.` call tests the held function before the
// arguments; `!` asserts it present.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
function arg<T>(v: T): T {
  log += "a";
  return v;
}
function key<K extends string>(k: K): K {
  log += "k";
  return k;
}
class P {
  v = 1;
  a(x: number): number {
    return this.v + x;
  }
  b = (x: number): number => 7 + x;
  get c(): (x: number) => number {
    log += "g";
    return (x: number) => 100 + x;
  }
}
function call(o: P, k: "a" | "b" | "c"): number {
  return o[key(k)](arg(1));
}
class Q {
  v = 3;
  a?(): number;
  b(): number {
    return this.v;
  }
}
function optional(o: Q, k: "a" | "b"): number | undefined {
  return o[k]?.();
}
class R {
  v = 3;
  a?: (x: number) => string;
  b(x: number): string {
    return "b" + x;
  }
}
function optionalArgs(o: R, k: "a" | "b"): string | undefined {
  return o[k]?.(arg(2));
}
function chained(o: R, k: "a" | "b"): number | undefined {
  return o[k]?.(1)?.length;
}
function asserted(o: R, k: "a" | "b"): string {
  return o[k]!(5);
}
class A {
  v = 1;
  m(): number {
    return this.v;
  }
  n = (): number => 5;
}
class B {
  w = 2;
  m = (): number => 20;
  n(): number {
    return this.w * 3;
  }
}
function union(c: A | B, k: "m" | "n"): number {
  return c[k]();
}
function generic<K extends "m">(c: A | B, k: K): number {
  return c[k]();
}
function genericAsserted<K extends "m">(c: A | B, k: K): number {
  return c[k]!();
}
type F = (n: number) => string;
function pad(v: string | { padStart: F; padEnd: F }, k: "padStart" | "padEnd"): string {
  return v[k](3);
}
function upper(
  v: string | { toUpperCase: () => string; toLowerCase: () => string },
  k: "toUpperCase" | "toLowerCase",
): string {
  return v[k]();
}
function stringKey<K extends "toUpperCase">(s: string, k: K): string {
  return s[k]();
}
function main(): number {
  check(call(new P(), "a") === 2 && log === "ka", 1);
  log = "";
  check(call(new P(), "b") === 8 && log === "ka", 2);
  log = "";
  check(call(new P(), "c") === 101 && log === "kga", 3);
  const q = new Q();
  check(optional(q, "a") === undefined && optional(q, "b") === 3, 4);
  // ((PRF-024, D-949) method-slot-write: an assignment of the method is
  // rejected; `Object.assign` writes the instance's own property alike.)
  // (PRF-158) method-write-by-call: the source is held as an `object`,
  // whose type names no method.
  Object.assign(q, { a: () => 9 } as object);
  check(optional(q, "a") === 9, 5);
  log = "";
  const r = new R();
  check(optionalArgs(r, "a") === undefined && log === "", 6);
  check(optionalArgs(r, "b") === "b2" && log === "a", 7);
  check(chained(r, "a") === undefined && chained(r, "b") === 2, 8);
  r.a = (x: number) => "z".repeat(x);
  check(asserted(r, "a") === "zzzzz" && asserted(r, "b") === "b5", 9);
  check(union(new A(), "m") === 1 && union(new A(), "n") === 5, 10);
  check(union(new B(), "m") === 20 && union(new B(), "n") === 6, 11);
  check(generic(new A(), "m") + generic(new B(), "m") === 21, 12);
  check(genericAsserted(new A(), "m") + genericAsserted(new B(), "m") === 21, 13);
  check(pad("a", "padStart") === "  a", 14);
  check(pad({ padStart: (n: number) => "s" + n, padEnd: (n: number) => "e" + n }, "padEnd") === "e3", 15);
  check(upper("Ab", "toUpperCase") === "AB" && upper("Ab", "toLowerCase") === "ab", 16);
  check(upper({ toUpperCase: () => "u", toLowerCase: () => "l" }, "toLowerCase") === "l", 17);
  check(stringKey("q", "toUpperCase") === "Q", 18);
  return failed;
}
