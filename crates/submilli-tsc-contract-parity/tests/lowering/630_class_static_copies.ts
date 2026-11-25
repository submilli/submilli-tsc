// result: 0
// `this` of a static method or accessor that differs by the class it runs
// on (INT-069, D-435): a copy of the member for each class of the script
// that extends its class, whose `this` is that class, called through it.
// A `this.k()` a subclass redeclares, a `this.s` a subclass owns since a
// write through it, a write `this.s = v` through a subclass, a getter and
// a setter, `super.m()` of a subclass's static, `this.m()` of a copy, a
// static initializer and a static block of a subclass, an arrow function's
// `this`, a key of several names, `?.`, `!` and a literal key, a narrowed
// read, three classes of a chain, and a private static.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static s: number = 1;
  static t: number = 2;
  static v: number | undefined = undefined;
  static k(): number {
    return 1;
  }
  static viaK(): number {
    return this.k();
  }
  static read(): number {
    return this.s;
  }
  static put(v: number): void {
    this.s = v;
  }
  static get p(): number {
    return this.s * 2;
  }
  static set p(v: number) {
    this.s = v;
  }
  static twice(): number {
    return this.read() + this.p;
  }
  static mk(): () => number {
    return () => this.s;
  }
  static byKey(k: "s" | "t"): number {
    return this[k];
  }
  static calls(): number {
    return this["read"]() + this.read!() + (this.read?.() ?? 0);
  }
  static narrowed(): number {
    if (this.v !== undefined) {
      return this.v;
    }
    return -1;
  }
  private static hidden(): number {
    return this.s + 1000;
  }
  static open(): number {
    return this.hidden();
  }
}
class D extends B {
  static s: number = 10;
  static v: number | undefined = 9;
  static k(): number {
    return 2;
  }
  static viaSuper(): number {
    return super.read() * 100 + super.viaK();
  }
}
class E extends D {
  static s: number = 20;
  static z: number = this.read() + this.viaK();
  static w: number = 0;
  static {
    E.w = this.twice();
  }
}
class F extends B {}
function main(): number {
  check(B.viaK() === 1 && D.viaK() === 2 && E.viaK() === 2, 1);
  check(B.read() === 1 && D.read() === 10 && E.read() === 20, 2);
  check(F.read() === 1, 3);
  F.s = 5;
  check(F.read() === 5 && B.read() === 1, 4);
  F.put(7);
  check(F.s === 7 && B.s === 1, 5);
  B.put(3);
  check(B.s === 3 && F.s === 7, 6);
  check(B.p === 6 && D.p === 20 && E.p === 40, 7);
  D.p = 11;
  check(D.s === 11 && B.s === 3 && E.s === 20, 8);
  check(D.twice() === 33, 9);
  check(D.mk()() === 11 && B.mk()() === 3, 10);
  check(D.byKey("s") === 11 && D.byKey("t") === 2, 11);
  check(E.calls() === 60, 12);
  check(B.narrowed() === -1 && D.narrowed() === 9, 13);
  check(D.viaSuper() === 1102, 14);
  check(E.z === 22 && E.w === 60, 15);
  check(D.open() === 1011 && B.open() === 1003, 16);
  return failed;
}
