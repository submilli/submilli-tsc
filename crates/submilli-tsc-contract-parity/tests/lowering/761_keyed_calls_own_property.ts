// result: 0
// Calls through `?.` or `!` by a key of several names whose objects read a
// name as its property's value (INT-085, D-507, INT-084's rule, D-502): a
// class's optional method, which a write may replace, and a method beside
// another class's field are read off the instance (its own property first,
// then the prototype's method), tested or asserted, and called with the
// instance as `this`; fields of every class are told apart by
// `instanceof` where the call tests them.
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
  n?(): number {
    return 2;
  }
}
class B {
  m?: () => number;
  n?: () => number;
}
function union(u: A | B, k: "m" | "n"): number {
  return u[k]?.() ?? -1;
}
class C {
  v = 4;
  m?(): number {
    return this.v;
  }
  n(): number {
    return 9;
  }
}
function one(c: C, k: "m" | "n"): number {
  return c[k]?.() ?? -1;
}
function asserted(c: C, k: "m" | "n"): number {
  return c[k]!();
}
class D {
  v = 1;
  m(): number {
    return this.v;
  }
  f?: () => number;
}
class E {
  w = 2;
  m(): number {
    return this.w * 10;
  }
  f?: () => number = () => 7;
}
function fields(u: D | E, k: "m" | "f"): number {
  return u[k]?.() ?? -1;
}
function main(): number {
  const a = new A();
  check(union(a, "m") === 1 && union(a, "n") === 2, 1);
  // ((PRF-024, D-949) method-slot-write: an assignment of a method is
  // rejected; `Object.assign` writes the instance's own property alike.)
  // (PRF-158) method-write-by-call: the source is held as an `object`,
  // whose type names no method.
  Object.assign(a, { m: undefined } as object);
  check(union(a, "m") === -1, 2);
  const b = new B();
  b.n = () => 7;
  check(union(b, "n") === 7 && union(b, "m") === -1, 3);
  const c = new C();
  check(one(c, "m") === 4 && one(c, "n") === 9, 4);
  check(asserted(c, "m") === 4 && asserted(c, "n") === 9, 5);
  Object.assign(c, { m: undefined } as object);
  check(one(c, "m") === -1, 6);
  Object.assign(c, { m: () => 5 } as object);
  check(one(c, "m") === 5 && asserted(c, "m") === 5, 7);
  check(fields(new D(), "f") === -1 && fields(new E(), "f") === 7, 8);
  check(fields(new D(), "m") === 1 && fields(new E(), "m") === 20, 9);
  return failed;
}
