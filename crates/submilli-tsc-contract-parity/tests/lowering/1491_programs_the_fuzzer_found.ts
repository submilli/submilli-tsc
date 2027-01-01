// result: 0
// Programs TypeScript accepts that the fuzzer found the compiler to fail on (HRD-001):
// each with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
// An element by a key of a type parameter, joined to a string.
interface Sized {
  size: number;
  name: string;
}
function joined<K extends keyof Sized>(of: Sized, key: K): string {
  return of[key] + "!";
}
function joinedAfter<T extends { a: number }, K extends "a">(of: T, key: K): string {
  const held = of[key];
  return "<" + held;
}
class Counter {
  count = 2;
  shown<K extends "count">(key: K): string {
    return this[key] + "?";
  }
}
// A member of two error classes of the prelude, past a test by one of them.
function named(error: RangeError | TypeError): string {
  const isRange = error instanceof RangeError;
  return `${isRange} ${error.name}`;
}
// An index signature of the intersection's own alias.
type Chain = [number] & { [key: string]: Chain | number };
type Tree = { v: number } & { [key: string]: Tree | number };
function branch(tree: Tree, key: string): string {
  const found = tree[key];
  return typeof found === "object" ? `at ${found.v}` : `${found}`;
}
// A rest parameter of a generic member's type beside a tuple.
function counted<T extends { a: number[] }>(...xs: T["a"] | [string]): number {
  return xs.length;
}
// A copy of a value of a union of tuples.
function copied(of: [number] | ["a"]): string {
  const copy: [number] | ["a"] = [...of];
  return `${copy.length} ${copy[0]}`;
}
// Calls and reads of a function beside a pattern that binds its name within.
function inner(): string {
  return "outer";
}
function shadowing(of: { inner: string }): string {
  const { inner } = of;
  return inner;
}
// A parameter's pattern whose default is the outer parameter's value.
function patterned(outer: { p?: { z?: number } }): string {
  const take = ({ p: { z } = { z: 4 } } = outer): string => `${z}`;
  return take() + take({ p: { z: 1 } });
}
// A generic function assigned where a plain function's type is declared.
function generic<T>(x: T): string {
  return `g${String(x)}`;
}
function plain(a: number): string {
  return `h${a}`;
}
type Plain = typeof plain;
function assigned(k: Plain | undefined): string {
  let and: Plain | undefined = k;
  and &&= generic;
  let or: Plain | undefined = k;
  or ||= generic;
  const both: Plain | undefined = k && generic;
  return `${and ? and(4) : "none"} ${or(4)} ${both ? both(4) : "none"}`;
}
// A function value whose rest is a generic intersection or an empty tuple.
type Rest = <T extends unknown[]>(...xs: (T & {}) | []) => number;
function rested(count: Rest): string {
  return `${count("a")} ${count()} ${count(1, "b")}`;
}
// A call by a generic key of a value of `T & {}`.
class One {
  m(): number {
    return 1;
  }
  n(): number {
    return 2;
  }
}
class Three {
  m(): number {
    return 3;
  }
  n(): number {
    return 4;
  }
}
function keyed<U extends One | Three, T extends U, K extends "m" | "n">(c: T & {}, k: K): number {
  return c[k]();
}
// A member tested again past the test that proved it.
interface Box {
  v: { a: number } | null;
}
let stale: boolean | null = null;
function setStale(): void {
  stale = true;
}
function told(box: Box | string): string {
  if (typeof box === "object" && box.v) {
    const no = !box.v;
    return `box ${no}`;
  }
  return String(box);
}
function throughStale(): string {
  if (stale) {
    return told(stale && "q");
  }
  return "no";
}
// An element of a match array that `instanceof` narrowed beside an array.
function firstOf(x: [] | RegExpMatchArray, i: number): string {
  if (x instanceof Uint8Array) {
    return `${x[i]}`;
  }
  return x[0] ?? "none";
}
// A write by a key of a literal type of a function that `instanceof` narrowed.
class Point {
  x = 1;
  y = 2;
}
function written(u: (() => Point) | { x: number; y: number }, k: "x", either: "x" | "y"): string {
  if (u instanceof Point) {
    u[k] = 7;
    u[either]++;
    return `${u.x} ${u.y}`;
  }
  return typeof u === "function" ? "function" : `${u[k]}`;
}
function writtenOf(u: () => Point, k: "x"): number {
  if (u instanceof Point) {
    u[k] = 9;
  }
  return u().x;
}
// An inherited signature whose type parameter has its parameter's name.
interface Named {
  m<x>(x?: string): string;
  n<y>(...y: y[]): number;
}
interface Inherits extends Named {}
// An instance of a class at a literal's type beside one at its primitive.
class Held<A> {
  value: A;
  constructor(value: A) {
    this.value = value;
  }
  shown(): string {
    return `<${this.value}>`;
  }
}
enum Color {
  Red,
  Blue,
}
function sized<T extends Set<"a">>(of: T | Set<string>): number {
  return of.size;
}
function held<T extends Held<"a">>(of: T | Held<string>): string {
  return of.shown();
}
function heldOf<T extends Held<Color.Red>>(of: T | Held<Color>): string {
  return of.shown();
}
// A spread into a rest of a generic intersection or a tuple, declared and of a function value.
function spread<T extends number[]>(...xs: (T & { extra?: number }) | []): number {
  return xs.length;
}
type Either = <T extends number[], U extends string[]>(...xs: (T & {}) | (U & {})) => number;
function spreadOf(count: Either, numbers: number[]): string {
  return `${count(...numbers)} ${count(1)} ${count("a", "b")}`;
}
// A member of a union whose type names itself through another class.
class Leaf {
  twig(length: number): (Twig & { length: number }) | string {
    return length === 0 ? "ab" : Object.assign(new Twig(), { length });
  }
}
class Twig {
  leaf(): (Leaf & { size: number }) | undefined {
    return undefined;
  }
}
type OfGeneric = (x: <T>(x: T) => T) => string;
const typeOf = <T>(x: T): string => typeof x;
function kept(k: OfGeneric | undefined): string {
  let z: OfGeneric | undefined = k;
  z &&= typeOf;
  return z ? z((x) => x) : "none";
}
type OfMapped = <T extends string>(...xs: { [K in T]: number }[] | [string]) => number;
function mapped(c: OfMapped): string {
  return `${c("a")} ${c()} ${c({ a: 1 })} ${c({ a: 1 }, { a: 2 })}`;
}
function shownOf<T extends string>(...xs: { [K in T]: number }[] | [string]): string {
  let all = `${xs.length}:`;
  for (const x of xs) all += typeof x === "string" ? x : JSON.stringify(x);
  return all;
}
export function main(): number {
  check(1, joined({ size: 3, name: "n" }, "size"), "3!");
  check(2, joined({ size: 3, name: "n" }, "name"), "n!");
  check(3, joinedAfter({ a: 5 }, "a"), "<5");
  check(4, new Counter().shown("count"), "2?");
  check(5, named(new TypeError("t")), "false TypeError");
  check(6, named(new RangeError("r")), "true RangeError");
  check(7, branch({ v: 1, w: { v: 2 } } as Tree, "w"), "at 2");
  check(8, branch({ v: 1, w: { v: 2 } } as Tree, "v"), "1");
  check(9, `${counted()} ${counted(1, 2)} ${counted("s")}`, "0 2 1");
  check(10, copied([4]) + copied(["a"]), "1 41 a");
  check(11, inner() + shadowing({ inner: "own" }), "outerown");
  check(12, patterned({ p: { z: 9 } }) + patterned({}), "9141");
  check(13, assigned(plain), "g4 h4 g4");
  check(14, assigned(undefined), "none g4 none");
  check(15, rested((...xs: unknown[]) => xs.length), "1 0 2");
  check(16, `${keyed(new One(), "m")} ${keyed(new Three(), "n")}`, "1 4");
  const before = throughStale();
  setStale();
  check(17, `${before} ${throughStale()} ${told({ v: null })} ${told({ v: { a: 1 } })}`, "no q [object Object] box false");
  const match = "abc".match(/b/);
  check(18, match ? firstOf(match, 0) : "", "b");
  check(19, `${written(new Point(), "x", "y")} ${written({ x: 3, y: 4 }, "x", "y")}`, "7 3 3");
  check(20, `${writtenOf(() => new Point(), "x")}`, "1");
  const inherits: Inherits = { m: (x?: string) => x ?? "none", n: (...y) => y.length };
  check(21, `${inherits.m()} ${inherits.m("s")} ${inherits.n(1, 2)}`, "none s 2");
  check(22, `${sized(new Set<"a">(["a"]))} ${sized(new Set(["p", "q"]))}`, "1 2");
  check(23, held(new Held<"a">("a")) + held(new Held<string>("s")), "<a><s>");
  check(24, heldOf(new Held(Color.Red)) + heldOf(new Held<Color>(Color.Blue)), "<0><1>");
  const numbers = [1, 2, 3];
  check(25, `${spread(...numbers)} ${spread()} ${spreadOf((...xs: unknown[]) => xs.length, numbers)}`, "3 0 3 1 2");
  const found = new Leaf().twig(0);
  check(26, `${found.length} ${new Leaf().twig(4).length}`, "2 4");
  check(27, `${kept(undefined)} ${kept((f) => f("p") + String(f(2)))}`, "none function");
  check(28, `${mapped((...xs: readonly unknown[]) => xs.length)} ${shownOf()} ${shownOf("t")}`, "1 0 1 2 0: 1:t");
  check(29, `${shownOf({ a: 1, b: 2 })} ${shownOf({ a: 1 }, { a: 3 })}`, '1:{"a":1,"b":2} 2:{"a":1}{"a":3}');
  return failed;
}
