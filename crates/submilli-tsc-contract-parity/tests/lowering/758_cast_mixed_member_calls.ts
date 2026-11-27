// result: 0
// A union's member that some values have as a method and others hold in a
// property, called through a cast that passes arguments past its
// parameters (INT-085, D-507, I-416): each property's function gets every
// argument, as JavaScript passes them; a method is called by its
// declaration; the arguments run once, in order. (A type parameter's value
// of such a bound, and a property held at an interface's call signature,
// viewed through its bound or its signature first, then as the cast's.)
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
  log += String(v);
  return v;
}
class A {
  k = 1;
  m(x: 1): number {
    return this.k + x;
  }
}
class B {
  j = 50;
  m = (x: 1, y?: string): number => 100 + x + (y === undefined ? 0 : y.length);
}
type O = { m: (x: 1) => number };
function call(u: A | B): number {
  return (u.m as (x: 1, y: string) => number)(arg(1), arg("qq"));
}
function callObject(u: A | O): number {
  return (u.m as (x: 1, y: string) => number)(1, "q");
}
function generic<T extends A | B>(u: T): number {
  return (u.m as (x: 1, y: string) => number)(1, "qq");
}
interface F {
  (x: 1, y?: string): number;
}
class C {
  m: F = (x: 1, y?: string): number => 200 + x + (y === undefined ? 0 : y.length);
}
function signature(u: A | C): number {
  return (u.m as (x: 1, y: string) => number)(1, "qq");
}
function bound<G extends (x: 1) => number>(u: A | { m: G }): number {
  return (u.m as (x: 1, y: string) => number)(1, "qq");
}
function unasserting(u: A | B): number {
  return (u.m as ((x: 1, y: string) => number) | undefined)!(1, "qq");
}
function charAt(u: string | { charAt: (i: number) => string }): string {
  return (u.charAt as (i: number, j: number) => string)(1, 2);
}
function main(): number {
  check(call(new A()) === 2 && log === "1qq", 1);
  log = "";
  check(call(new B()) === 103 && log === "1qq", 2);
  const wide = (x: 1, y?: string): number => (y === undefined ? -1 : y.length);
  check(callObject({ m: wide }) === 1 && callObject(new A()) === 2, 3);
  check(charAt("ab") === "b", 4);
  check(charAt({ charAt: (i: number) => "z" + i }) === "z1", 5);
  check(generic(new A()) === 2 && generic(new B()) === 103, 6);
  check(signature(new A()) === 2 && signature(new C()) === 203, 7);
  const wider = (x: 1, y?: string): number => 300 + x + (y === undefined ? 0 : y.length);
  check(bound(new A()) === 2 && bound({ m: wider }) === 303, 8);
  check(unasserting(new A()) === 2 && unasserting(new B()) === 103, 9);
  return failed;
}
