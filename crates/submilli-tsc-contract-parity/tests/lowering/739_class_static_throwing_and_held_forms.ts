// result: 0
// Writes JavaScript rejects or that define an own property, in a write by
// a key of several names and in an assignment pattern used as a value, and
// `new this(...)` of a spread into constructors of fewer parameters of
// several subclasses (INT-074, D-493, D-494): a copy's write of an
// accessor runs its setter (PRF-020: of a getter alone, a `TypeError`
// TypeScript allows, is a row's error now); a pattern's write through
// `super` over the running class's own accessor throws, below an inherited
// accessor defines; a static setter in a pattern used as a value; each
// subclass's constructor takes the arguments it declares.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class K {
  static s: number = 1;
  static t: number = 2;
  static w(k: "s" | "t"): number {
    const r = (this[k] = 5);
    return r;
  }
}
// (PRF-020, D-933) `KG`'s getter has its setter: a getter alone over the
// base's writable static field is row `readonly-member-view`'s error since
// PRF-020, so the copy's write reaches the setter, which keeps nothing.
class KG extends K {
  static get s(): number {
    return 7;
  }
  static set s(v: number) {}
}
class A {
  static s: number = 1;
}
class B extends A {
  static arrays(v: number): number[] {
    const r = ([super.s] = [v]);
    return r;
  }
  static objects(v: number): { a: number } {
    const r = ({ a: super.s } = { a: v });
    return r;
  }
}
class C extends B {
  static n: number = 0;
  static get s(): number {
    return 2;
  }
  static set s(v: number) {
    C.n = v;
  }
}
class E extends C {}
class X {
  static n: number = 0;
  static get p(): number {
    return X.n;
  }
  static set p(v: number) {
    X.n = v * 10;
  }
}
class P {
  n: number;
  constructor(a: number, b: number) {
    this.n = a + b;
  }
  static make(): number {
    const t = [1, 2] as const;
    return new this(...t).n;
  }
}
class Q1 extends P {
  constructor(a: number) {
    super(a, 100);
  }
}
class Q2 extends P {
  constructor(a: number) {
    super(a, 200);
  }
}
function main(): number {
  check(K.w("s") === 5 && KG.w("t") === 5 && KG.t === 5, 1);
  let threw = false;
  try {
    KG.w("s");
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(!threw && KG.s === 7, 2);
  let own = false;
  try {
    C.arrays(3);
  } catch (e) {
    own = e instanceof TypeError;
  }
  check(own && C.n === 0, 3);
  check(E.arrays(4)[0] === 4 && E.s === 4 && C.n === 0, 4);
  check(E.objects(6).a === 6 && E.s === 6 && A.s === 1, 5);
  const r = ([X.p] = [5]);
  check(r[0] === 5 && X.n === 50, 6);
  check(P.make() === 3 && Q1.make() === 101 && Q2.make() === 201, 7);
  return failed;
}
