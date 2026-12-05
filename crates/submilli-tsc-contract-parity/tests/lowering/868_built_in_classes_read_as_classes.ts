// result: 0
// The objects of the global scope as classes (INT-123's re-pin: `Map` and
// `Set`, SUB-489; `RegExp`, SUB-2580; `TextEncoder` and `TextDecoder`,
// SUB-2582): a member of a union of a built-in class and an object or
// another class, told apart by the value; a built-in method only tested;
// a member by a key of one name, of several names and of a type
// parameter; a `new` of an instantiation expression; a cast to a built-in
// class, which tests the class (a `Map` and a `Set` by their entries); a
// cast to a generic interface a `RegExp` satisfies; an inherited field
// read by a literal key off a script interface whose base is a class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function hasOf(u: Map<string, number> | { has(k: string): boolean }): boolean {
  return u.has("a");
}
function eitherHas(u: Map<string, number> | Set<string>): boolean {
  return u.has("a");
}
class A {
  get?(k: string): number {
    return 1;
  }
  has?(k: string): boolean {
    return true;
  }
}
function optionalGet(u: A | Map<string, number>): unknown {
  return u.get?.("x");
}
function byKeys(u: A | Map<string, number>, k: "get" | "has"): unknown {
  return u[k]?.("x");
}
function kinds(m: Set<number>, k: "size" | "has"): string {
  return typeof m[k];
}
function tested(m: Map<string, number>): string {
  return typeof m.get;
}
const K = "size";
enum E {
  S = "size",
}
function sizes(m: Map<string, number>): number {
  return m[K] + m[E.S];
}
let keys = 0;
function key(): "lastIndex" {
  keys = keys + 1;
  return "lastIndex";
}
function last(r: RegExp): number {
  r[key()] = 2;
  return r[key()];
}
function atConstraint<K extends "size">(t: Map<string, number>, k: K): number {
  return t[k] * 2;
}
function writeSize<K extends "size">(m: Set<number>, k: K): string {
  try {
    m[k] = 5;
    return "written";
  } catch (e) {
    return e instanceof TypeError ? "TypeError" : "other";
  }
}
function view(m: ReadonlyMap<string, number>): number {
  return m.get("a") ?? -1;
}
function asMap(u: unknown): number {
  try {
    return (u as Map<string, number>).size;
  } catch (e) {
    return -1;
  }
}
function asEncoder(u: unknown): number {
  try {
    return (u as TextEncoder).encode("ab").length;
  } catch (e) {
    return -1;
  }
}
interface Src<T> {
  source: string;
  flags: string;
  tag?: T;
}
function sourceOf<T>(u: unknown): string {
  return (u as Src<T>).source;
}
class C {
  x = 1;
  get g(): number {
    return 2;
  }
}
interface I extends C {
  y: number;
}
function inherited(i: I): number {
  return i["x"] + i["g"] + i.y;
}
class D extends C {
  y = 5;
}
function main(): number {
  const m = new Map<string, number>([["a", 5]]);
  const s = new Set<string>(["b"]);
  check(hasOf(m), 1);
  check(!hasOf({ has: (k: string) => k !== "a" }), 2);
  check(eitherHas(m), 3);
  check(!eitherHas(s), 4);
  check(optionalGet(new A()) === 1, 5);
  check(optionalGet(m) === undefined, 6);
  check(byKeys(new A(), "get") === 1, 7);
  check(byKeys(m, "has") === false, 8);
  check(kinds(new Set<number>([1]), "size") === "number", 9);
  check(kinds(new Set<number>(), "has") === "function", 10);
  check(tested(m) === "function", 11);
  check(sizes(m) === 2, 12);
  check(last(/a/g) === 2 && keys === 2, 13);
  check(atConstraint(m, "size") === 2, 14);
  check(writeSize(new Set<number>(), "size") === "TypeError", 15);
  check(view(m) === 5, 16);
  check(new (Map<string, number>)().size === 0, 17);
  check(asMap(m) === 1, 18);
  check(asMap(s) === -1, 19);
  check(asEncoder(new TextEncoder()) === 2, 20);
  check(asEncoder({ encode: (t: string) => new Uint8Array(1) }) === -1, 21);
  check(sourceOf<number>(/q+/) === "q+", 22);
  check(sourceOf<number>({ source: "s", flags: "" }) === "s", 23);
  check(inherited(new D()) === 8, 24);
  check(inherited({ x: 1, g: 2, y: 3 }) === 6, 25);
  return failed;
}
