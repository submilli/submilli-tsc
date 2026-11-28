// result: 0
// A script interface's method beside an object type's property, called
// plainly or through a cast (INT-087, I-441): the property read by name off
// whatever object the value is (a class's instance, its method on the
// prototype; an object literal, its own property), called with the
// receiver; two interfaces' methods, a string and an array whose method an
// interface names, a key, `?.`, `!`, and the receiver and the arguments
// each evaluated once, in order.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I {
  m(x: number): number;
}
type B = { m: (x: number) => number };
class C implements I {
  v = 1;
  m(x: number): number {
    return x + this.v;
  }
}
interface J {
  m(x: number): number;
  j: number;
}
function plain(u: I | B): number {
  return u.m(1);
}
function cast(u: I | B): number {
  return (u.m as (x: number, y: number) => number)(1, 2);
}
function two(u: I | J): number {
  return u.m(10);
}
function keyed(u: I | B): number {
  return u["m"](3);
}
function tested(u: I | B | undefined): number {
  return u?.m(4) ?? -1;
}
function asserted(u: I | B): number {
  return u.m!(5);
}
let log = "";
function at(u: I | B, s: string): I | B {
  log += s;
  return u;
}
function n(x: number): number {
  log += String(x);
  return x;
}
interface L {
  at(i: number): string | undefined;
}
type A = { at: (i: number) => string | undefined };
function element(u: L | A): string {
  return u.at(1) ?? "-";
}
interface O {
  m(x: number, y?: number): number;
}
class D implements O {
  m(x: number, y?: number): number {
    return x + (y ?? 50);
  }
}
function optional(u: O | B): number {
  return u.m(1);
}
function main(): number {
  const c = new C();
  const b: B = { m: (x: number): number => x + 2 };
  check(plain(c) === 2, 1);
  check(plain(b) === 3, 2);
  check(cast(c) === 2, 3);
  check(cast(b) === 3, 4);
  check(two(c) === 11, 5);
  check(two({ j: 1, m: (x: number): number => x * 2 }) === 20, 6);
  check(keyed(c) === 4 && keyed(b) === 5, 7);
  check(tested(c) === 5 && tested(b) === 6 && tested(undefined) === -1, 8);
  check(asserted(c) === 6 && asserted(b) === 7, 9);
  log = "";
  check(at(c, "r").m(n(7)) === 8 && log === "r7", 10);
  check(element("xyz") === "y", 11);
  check(element({ at: (i: number): string => "o" + String(i) }) === "o1", 12);
  check(element([] as string[]) === "-", 13);
  check(optional(new D()) === 51 && optional(b) === 3, 14);
  c.v = 100;
  check(plain(c) === 101, 15);
  return failed;
}
