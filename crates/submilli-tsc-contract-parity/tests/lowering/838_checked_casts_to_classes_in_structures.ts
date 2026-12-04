// result: 0
// Checked casts to classes inside other targets and at type arguments
// whose fields of a type parameter are data (INT-120, D-667).
class Shape { constructor(readonly sides: number) {} }
class Box<T> { constructor(readonly value: T) {} }
class Lazy<T> { constructor(readonly get: () => T) {} }
class M<T> { constructor(readonly f: () => number, readonly v: T) {} }
class W<T> extends Lazy<number> { constructor(readonly v: T) { super(() => 1); } }
function m(u: unknown): number { return (u as M<number>).v; }
function w(u: unknown): string { return (u as W<string>).v; }
function pair(u: unknown): number { const p = u as [Box<number>, Box<string>]; return p[0].value + p[1].value.length; }
function nested(u: unknown): number { return (u as { s: Shape }).s.sides; }
function list(u: unknown): number { return (u as Shape[])[0].sides; }
function tuple(u: unknown): number { return (u as [Shape, number])[0].sides; }
function refined<T>(u: unknown): number { return (u as T & { a: number }).a; }
function main(): number {
  assert(m(new M(() => 1, 4)) === 4, "a field of no type parameter");
  assert(w(new W("s")) === "s", "a base at concrete arguments");
  assert(pair([new Box(1), new Box("ab")]) === 3, "a class twice");
  assert(nested({ s: new Shape(3) }) === 3, "a class in an object");
  assert(list([new Shape(4)]) === 4, "a class in an array");
  assert(tuple([new Shape(5), 1]) === 5, "a class in a tuple");
  assert(refined<{ b: number }>({ a: 6, b: 1 }) === 6, "a refinement of no class");
  return 0;
}
