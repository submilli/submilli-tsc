// result: 0
// A member called through a cast to a type its own is assignable to, of a
// generic member or cast, or of several signatures (INT-082, I-395, D-483):
// the member's own call, at the type arguments the cast's instantiation
// gives, bound by the signature the call resolved to.
class C {
  static s = 2;
  static g<T>(x: T): number { return this.s; }
  static m(x: number | string): number { return typeof x === "number" ? x + this.s : x.length; }
}
class Box<T> {
  constructor(public v: T) {}
  map<U>(f: (x: T) => U): U { return f(this.v); }
}
type Both = ((x: number) => number) & ((x: string) => number);
function main(): number {
  if ((C.g as (x: number) => number)(1) !== 2) return 1;
  if ((C.g as <U>(x: U) => number)("a") !== 2) return 2;
  if ((C.m as Both)(1) !== 3) return 3;
  if ((C.m as Both)("abc") !== 3) return 4;
  const b = new Box(3);
  if ((b.map as (f: (x: number) => number) => number)((x) => x * 2) !== 6) return 5;
  if ((b.map as (f: (x: number) => string) => unknown)((x) => "v" + x) !== "v3") return 6;
  return 0;
}
