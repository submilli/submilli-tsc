// result: 0
// A union's member of methods and properties through a cast past its
// parameters (INT-087, I-446): by a spread (bound by the cast's
// signature), a `!` before the cast and a `!` around one of a type of
// `undefined`, a `?.`, a property of a union of function types, a key; a
// plain call of a property of a union of function types beside a method;
// a plain call with a tuple's spread (I-447). JavaScript passes every
// argument to the function each value has, the method on its receiver;
// `undefined` (`?.`) or a `TypeError` (`!`, O-42) where an optional
// property holds none.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  k = 1;
  m(x: 1): number {
    return this.k + x;
  }
}
class B {
  m = (x: 1, y?: string): number => 100 + (y === undefined ? 0 : y.length);
}
class P {
  m?: (x: 1, y?: number) => number = (x: 1, y?: number): number => 100 + (y ?? 0);
}
class U {
  m: ((x: 1) => number) | ((x: 1, y?: string) => number) = (x: 1, y?: string): number =>
    200 + (y === undefined ? 0 : y.length);
}
const xs: [string] = ["abcd"];
function spread(u: A | B): number {
  return (u.m as (x: 1, y: string) => number)(1, ...xs);
}
function assertedBefore(u: A | P): number {
  try {
    return (u.m! as (x: 1, y: number) => number)(1, 2);
  } catch (e) {
    return e instanceof TypeError ? -7 : -8;
  }
}
function assertedAround(u: A | P): number {
  try {
    return (u.m as ((x: 1, y: number) => number) | undefined)!(1, 3);
  } catch (e) {
    return e instanceof TypeError ? -7 : -8;
  }
}
function tested(u: A | P): number {
  return (u.m as ((x: 1, y: number) => number) | undefined)?.(1, 4) ?? -1;
}
function testedSpread(u: A | B): number {
  return (u.m as ((x: 1, y: string) => number) | undefined)?.(1, ...xs) ?? -1;
}
function unionProperty(u: A | U): number {
  return (u.m as (x: 1, y: string) => number)(1, "abc");
}
function unionPlain(u: A | U): number {
  return u.m(1);
}
function keyed(u: A | B, k: "m"): number {
  return (u[k] as (x: 1, y: string) => number)(1, "ab");
}
function tupleSpread(u: A | B): number {
  return u.m(...([1] as [1]));
}
let log = "";
function arg(s: string): string {
  log += s;
  return s;
}
function ordered(u: A | B): number {
  return (u.m as (x: 1, y: string) => number)(1, ...([arg("q")] as [string]));
}
function main(): number {
  const a = new A();
  const p = new P();
  const empty = new P();
  empty.m = undefined;
  check(spread(a) === 2 && spread(new B()) === 104, 1);
  check(assertedBefore(a) === 2 && assertedBefore(p) === 102, 2);
  check(assertedBefore(empty) === -7, 3);
  check(assertedAround(a) === 2 && assertedAround(p) === 103, 4);
  check(assertedAround(empty) === -7, 5);
  check(tested(a) === 2 && tested(p) === 104 && tested(empty) === -1, 6);
  check(testedSpread(a) === 2 && testedSpread(new B()) === 104, 7);
  check(unionProperty(a) === 2 && unionProperty(new U()) === 203, 8);
  check(unionPlain(a) === 2 && unionPlain(new U()) === 200, 9);
  check(keyed(a, "m") === 2 && keyed(new B(), "m") === 102, 10);
  check(tupleSpread(a) === 2 && tupleSpread(new B()) === 100, 11);
  log = "";
  check(ordered(a) === 2 && ordered(new B()) === 101 && log === "qq", 12);
  return failed;
}
