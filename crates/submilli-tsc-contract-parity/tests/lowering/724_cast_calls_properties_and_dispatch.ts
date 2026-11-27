// result: 0
// Calls through casts INT-082's behavior review, round 1, found (I-395,
// D-483): a function a property holds called with arguments past its
// declared parameters (it may take more: the cast's value called with
// every argument); a dispatched call through a cast of a union of classes
// with fewer arguments, a spread and more; a `!` around a cast of a
// method; and a method of a type parameter's value of a class bound by a
// key of several names.
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
type O = { f?: (x: number) => number };
class F { f: (x: number) => number = (x: number, y?: number) => x + (y ?? 100); }
class A { m(x: number | undefined, y: number | undefined): number { return (x ?? 7) + (y ?? 100); } }
class B { m(x: number | undefined, y: number | undefined): number { return (x ?? 8) * (y ?? 2); } }
function pick(i: number): A | B { return i ? new A() : new B(); }
class C { static s = 1; static n(x: number): number { return x + this.s; } }
class P { v = 3; a(x: number): number { return this.v + x; } b(x: number): number { return this.v * x; } }
class Q extends P { a(x: number): number { return 100 + x; } }
function keyed<T extends P>(t: T, k: "a" | "b"): number { return L("r", t)[L("k", k)](L("x", 2)); }
function main(): number {
  const o: O = { f: (x: number, y?: number) => x + (y ?? 100) };
  if ((o.f! as (x: number, y?: number) => number)(1, 2) !== 3) return 1;
  const p: { f: (x: number) => number } = { f: (x: number, y?: number) => x + (y ?? 100) };
  if ((p.f as (x: number, y?: number) => number)(1, 2) !== 3) return 2;
  if ((new F().f as (x: number, y?: number) => number)(1, 2) !== 3) return 3;
  if ((p.f as (x: number, y?: number) => number)(1) !== 101) return 4;
  if ((pick(0).m as (...a: number[]) => number)(1) !== 2 || (pick(1).m as (...a: number[]) => number)(1) !== 101) return 5;
  const xs: number[] = [1, 2, 3];
  if ((pick(0).m as (...a: number[]) => number)(...xs) !== 2 || (pick(1).m as (...a: number[]) => number)(...xs) !== 3) return 6;
  log = "";
  if ((L("p", pick(1)).m as (x: number, y: number, z?: string) => number)(L("1", 1), L("2", 2), L("3", "z")) !== 3 || log !== "p123") return 7;
  if (((C.n as ((x: number) => number) | undefined)!)(1) !== 2) return 8;
  if (((C.n as (x: number) => number)!)(2) !== 3) return 9;
  log = "";
  if (keyed(new P(), "a") !== 5 || keyed(new Q(), "a") !== 102 || keyed(new Q(), "b") !== 6 || log !== "rkxrkxrkx") return 10;
  return 0;
}
