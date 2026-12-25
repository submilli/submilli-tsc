// result: 0
// trusts its guards: `"label" in this` tests no label's type
// A narrowed `this` (INT-067, D-428): as a value (an argument, a
// variable's, a pattern's of a declaration and of an assignment), narrowed
// twice (`instanceof B` within `instanceof A`'s branch), to a union of
// subclasses (as a receiver and as a value), and to no subclass (`"z" in this`, a `this is I` guard,
// `instanceof` of an unrelated class) as the receiver of its class's
// member; a class's optional method called through `?.` and `!` off a
// narrowed `this` and off a receiver an optional chain tests.
// (`E` extends `D`: TypeScript's subtype reduction holds the union of
// `this & D` and `this & E` at `this & D`, which an `E` is; two unrelated
// classes of one shape there would be row `nominal-classes`' error,
// PRF-019.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Named {
  label: string;
}
class A {
  v: number = 1;
  m(): number {
    if (this instanceof B) {
      const { v, w } = this;
      let x = 0;
      ({ w: x } = this);
      const b: B = this;
      return v + w + x + take(this) + b.w;
    }
    return 0;
  }
  k(): number {
    if (this instanceof B) {
      if (this instanceof C) {
        return this.c + this.w;
      }
      return this.w;
    }
    if (this instanceof D || this instanceof E) {
      return this.u + this.v;
    }
    return 0;
  }
  isNamed(): this is Named {
    return "label" in this;
  }
  plain(): number {
    if ("z" in this) {
      return this.v + 1;
    }
    if (this.isNamed()) {
      this.v = 30;
      return this.v;
    }
    if (this instanceof Other) {
      return this.v + 100;
    }
    return this.v;
  }
  union(): number {
    if (this instanceof D || this instanceof E) {
      return pick(this);
    }
    return -1;
  }
  opt?(): number {
    return 4;
  }
  t(): number {
    if (this instanceof B) {
      return (this.opt?.() ?? 0) + this.opt!();
    }
    return -1;
  }
}
class B extends A {
  w: number = 2;
}
class C extends B {
  c: number = 3;
}
class D extends A {
  u: number = 4;
}
class E extends D {
  u: number = 5;
}
class N extends A {
  label: string = "n";
}
class Other {
  y: number = 2;
}
function take(b: B): number {
  return b.w * 10;
}
function pick(x: D | E): number {
  return x.v * (x instanceof E ? 10 : 1);
}
function opt(w: A | undefined): number {
  return (w?.opt?.() ?? -1) + (w?.opt!() ?? -2);
}
function main(): number {
  check(new B().m() === 27 && new A().m() === 0, 1);
  check(new C().k() === 5 && new B().k() === 2 && new D().k() === 5 && new E().k() === 6, 2);
  check(new A().k() === 0, 3);
  check(new A().plain() === 1 && new N().plain() === 30, 4);
  check(new B().t() === 8 && new A().t() === -1, 5);
  check(opt(new A()) === 8 && opt(undefined) === -3, 6);
  check(new D().union() === 1 && new E().union() === 10 && new A().union() === -1, 7);
  return failed;
}
