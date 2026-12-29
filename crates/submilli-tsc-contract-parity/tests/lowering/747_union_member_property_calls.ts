// result: 0
// trusts its guards: no test is of an optional member
// A `?.` or `!` call of a member some classes of a union have as a method
// and other values not (INT-084, D-502, I-375): read as its property's
// value off whatever object the value is (the method, a field's function,
// a bodyless optional method's `undefined`), called with the receiver; a
// primitive's method by its tag; a `this` narrowed to what its class does
// not declare; a call by a key of one literal type of a union of an object
// type and a class; a key that runs after the receiver; a script interface's
// method signature; a `!` through a cast whose call is the member's.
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
  v = 1;
  m?(): number {
    return this.v;
  }
}
class B {
  m?(): number;
}
class F {
  w = 2;
  m?: () => number = () => this.w;
}
type O = { m?(): number };
function opt(u: A | B | F | O): number {
  return u.m?.() ?? 9;
}
function asserted(u: A | F): number {
  return u.m!();
}
function tested(w: A | B | undefined): number {
  return w?.m?.() ?? 5;
}
function keyed(u: A | F): number {
  const k = "m";
  return (u["m"]?.() ?? 0) * 10 + (u[k]?.() ?? 0);
}
class S {
  at?(i: number): string {
    return "s" + String(i);
  }
}
function prim(u: S | string): string {
  return String(u.at?.(1));
}
interface G {
  greet?(): string;
}
class C {
  isG(): this is G {
    return true;
  }
  run(): string {
    if (this.isG()) {
      return (this.greet?.() ?? "none") + "/" + (this instanceof H ? this.greet!() : "-");
    }
    return "no";
  }
}
class H extends C {
  greet(): string {
    return "hi";
  }
}
interface G2 {
  g?(x: number): number;
  h?(): number;
}
class C2 {
  isG(): this is G2 {
    return true;
  }
  run(): number {
    if (this.isG()) {
      return this.g!(this.h!()) + (this.g?.(this.h?.() ?? 1) ?? 0);
    }
    return 0;
  }
}
class D2 extends C2 {
  g(x: number): number {
    return x * 10;
  }
  h(): number {
    return 3;
  }
}
class K {
  m(): number {
    return 3;
  }
}
function byKey(o: { m(): number } | K): number {
  const k = "m";
  return o[k]();
}
let keys = "";
function key(): "m" {
  keys += "k";
  return "m";
}
function keyedEffects(a: A, u: A | F): number {
  return (a[(keys += "c", "m")]?.() ?? 0) + (u[key()]?.() ?? 0) + u[key()]!();
}
interface J {
  m?(): number;
}
function signature(u: A | J): number {
  return u.m?.() ?? 9;
}
function cast(u: A | F): unknown {
  return (u.m as (() => unknown) | undefined)!();
}
function generic<T extends A | B>(t: T): number {
  return t.m?.() ?? 6;
}
function main(): number {
  const b = new B();
  check(opt(new A()) === 1, 1);
  check(opt(b) === 9, 2);
  check(opt(new F()) === 2, 3);
  check(opt({}) === 9, 4);
  check(opt({ m: () => 4 }) === 4, 5);
  // ((PRF-024, D-949) method-slot-write: an assignment of the method is
  // rejected; `Object.assign` writes the instance's own property alike.)
  // (PRF-158) method-write-by-call: the source is held as an `object`,
  // whose type names no method.
  Object.assign(b, { m: () => 7 } as object);
  check(opt(b) === 7, 6);
  check(asserted(new A()) === 1, 7);
  check(asserted(new F()) === 2, 8);
  check(tested(new A()) === 1, 9);
  check(tested(new B()) === 5, 10);
  check(tested(undefined) === 5, 11);
  check(keyed(new A()) === 11, 12);
  check(keyed(new F()) === 22, 13);
  check(prim(new S()) === "s1", 14);
  check(prim("xyz") === "y", 15);
  check(new C().run() === "none/-", 16);
  check(new H().run() === "hi/hi", 17);
  check(byKey(new K()) === 3, 18);
  check(byKey({ m: () => 8 }) === 8, 19);
  check(generic(new A()) === 1, 20);
  check(generic(new B()) === 6, 21);
  check(keyedEffects(new A(), new F()) === 5, 22);
  check(keys === "ckk", 23);
  const none: J = {};
  check(signature(new A()) === 1, 24);
  check(signature(none) === 9, 25);
  check(signature({ m: () => 3 }) === 3, 26);
  check(cast(new A()) === 1, 27);
  check(cast(new F()) === 2, 28);
  check(new D2().run() === 60, 29);
  return failed;
}
