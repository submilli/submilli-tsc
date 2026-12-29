// result: 0
// A class's optional method called through `?.` or `!` (INT-084, D-502,
// I-387, I-347): read as its property's value off the instance, which a
// write of the script or of the library (`Object.assign`) may have
// replaced by an own property, maybe `undefined`, and called with the
// receiver; through a subclass's field or parameter property over it, an
// alias's write, a key, a type parameter's value, `this`, a cast whose
// call is the member's, a `satisfies`; through `super`, the base's
// prototype's method, whatever own property the instance holds; a `!`
// inside a cast, which asserts the property's value (O-42: a `TypeError`
// where JavaScript erases the `!` and gives `undefined` to the `?.`).
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  v = 3;
  m?(): number {
    return this.v;
  }
  0?(): number {
    return 10;
  }
  run(): number {
    return this.m?.() ?? 7;
  }
}
// ((PRF-024, D-949) method-slot-write: an assignment of the method is
// rejected; `Object.assign` writes the instance's own property alike.)
function clear(c: C): void {
  Object.assign(c, { m: undefined } as object);
}
class D extends C {
  override m?: () => number;
}
class E extends C {
  constructor(public override m: (() => number) | undefined) {
    super();
  }
}
class SuperBase {
  sm?(): number {
    return 21;
  }
}
class SuperDerived extends SuperBase {
  viaSuper(): number {
    return super.sm?.() ?? 0;
  }
}
class NarrowBase {
  m?(): number {
    return 30;
  }
  t(): number {
    if (this instanceof NarrowSub) {
      return (this.m?.() ?? 31) + 100;
    }
    return 0;
  }
}
class NarrowSub extends NarrowBase {}
function throwsTypeError(f: () => unknown): boolean {
  try {
    f();
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}
function generic<T extends C>(t: T): number {
  return t.m?.() ?? 8;
}
function main(): number {
  const c = new C();
  check((c.m?.() ?? 9) === 3, 1);
  check(c.m!() === 3, 2);
  check(c.run() === 3, 3);
  check(generic(c) === 3, 4);
  check((c[0]?.() ?? 0) === 10, 5);
  check(((c.m as (() => number) | undefined)?.() ?? 0) === 3, 6);
  check(((c.m satisfies (() => number) | undefined)?.() ?? 0) === 3, 18);
  check((c.m satisfies unknown)!() === 3, 19);
  clear(c);
  check(((c.m satisfies unknown)?.() ?? 20) === 20, 20);
  check((c.m?.() ?? 9) === 9, 7);
  check(c.run() === 7, 8);
  check(generic(c) === 8, 9);
  check(((c.m as (() => unknown) | undefined)?.() ?? 1) === 1, 10);
  const a = new C();
  const alias: { m?: () => number } = a;
  alias.m = () => 5;
  check(a.m!() === 5, 11);
  check((a["m"]?.() ?? 0) === 5, 12);
  const b = new C();
  Object.assign(b, { m: undefined } as object);
  check((b.m?.() ?? 4) === 4, 13);
  Object.assign(b, { m: () => 6 } as object);
  check(b.m!() === 6, 14);
  const d: C = new D();
  check((d.m?.() ?? 2) === 2, 15);
  const e: C = new E(() => 11);
  check((e.m?.() ?? 0) === 11, 16);
  const f: C = new E(undefined);
  check((f.m?.() ?? 12) === 12, 17);
  // Through `super`, the base's prototype's method, whatever own property
  // the instance holds.
  const sd = new SuperDerived();
  Object.assign(sd, { sm: undefined } as object);
  check(sd.viaSuper() === 21, 21);
  check((sd.sm?.() ?? 22) === 22, 22);
  // A `!` inside a cast asserts the property's value (O-42): the cast's
  // `?.` tests nothing, and where the value is `undefined` the `!` throws.
  const e2 = new C();
  check((e2.m! as () => number)?.() === 3, 25);
  check((<() => number>e2.m!)() === 3, 26);
  clear(e2);
  check(throwsTypeError(() => (e2.m! as () => number)?.()), 27);
  check(throwsTypeError(() => (e2["m"]! as () => number)()), 28);
  // Off a `this` narrowed to a subclass.
  const ns = new NarrowSub();
  check(ns.t() === 130, 23);
  Object.assign(ns, { m: undefined } as object);
  check(ns.t() === 131, 24);
  return failed;
}
