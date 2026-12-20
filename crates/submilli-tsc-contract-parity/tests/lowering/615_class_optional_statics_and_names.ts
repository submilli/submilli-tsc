// result: 0
// Optional static methods (INT-067, D-428): one of a body is defined, its
// `?.` and `!` call it, its value is its function; a bodyless one is
// `undefined` (its write is a method's, rejected since: PRF-024, D-949,
// row `method-slot-write`). A static method beside an instance's method
// named `static#<name>` (I-335). A computed name the checker names by one
// literal (`[k]`, `[o.k]`), evaluated where the class is defined, before
// the static initializers. `super.toString()` of a chain of the script's
// classes, `Object.prototype`'s.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let order = "";
class Keys {
  static get z(): "z" {
    order += "k";
    return "z";
  }
}
class C {
  static m?(): number {
    return 1;
  }
  static n?(): number;
}
class D extends C {}
class A {
  static sm(): number {
    return 1;
  }
  "static#sm"(): number {
    return 2;
  }
}
const k = "y";
const n = 2;
class Named {
  static first: string = (order += "f");
  [k]: number = 1;
  [n](): number {
    return 7;
  }
  static [k]: number = 3;
  [Keys.z]: string = "zz";
}
class CtorNamed {
  ["constructor"]: number = 1;
}
class CtorGetter {
  get ["constructor"](): number {
    return 3;
  }
}
class Base {
  x = 1;
}
class Shown extends Base {
  t(): string {
    return super.toString() + "|" + super["toString"]();
  }
  toString(): string {
    return "shown";
  }
}
function main(): number {
  const f = C.m;
  check((C.m?.() ?? 0) === 1 && C.m!() === 1 && (D.m?.() ?? 0) === 1 && f!() === 1, 1);
  check(C.n === undefined, 2);
  check(C.n?.() === undefined && D.n?.() === undefined, 9);
  const sm = A.sm;
  check(A.sm() === 1 && new A()["static#sm"]() === 2 && sm() === 1, 4);
  const named = new Named();
  check(named.y === 1 && named[k] === 1 && named[2]() === 7 && Named.y === 3, 5);
  check(named.z === "zz" && order === "kf", 6);
  check(new Shown().t() === "[object Object]|[object Object]", 7);
  check(`${new Shown()}` === "shown", 8);
  check(new CtorNamed().constructor === 1 && new CtorGetter().constructor === 3, 10);
  return failed;
}
