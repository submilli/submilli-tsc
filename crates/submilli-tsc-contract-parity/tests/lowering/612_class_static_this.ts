// result: 0
// `this` of a static method or accessor (INT-067, D-428): the class it is
// called through, which the lowering names where it is one class's
// statics for every class the member may run on: a read, a call and a
// write of a static through `this` in a static method, a getter and a
// setter, an arrow function's `this` in one, a parameter's default, a
// static method called through a subclass and through `this` of another,
// and a class of no subclass whose static method updates its static
// through `this`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Base {
  static s: number = 1;
  static get p(): number {
    return this.s + 10;
  }
  static set p(v: number) {
    Base.s = v - 10;
  }
  static m(): number {
    return this.s + this.p + this.k();
  }
  static k(): number {
    return 100;
  }
  static arrow(): number {
    const f = (n: number): number => this.s * n;
    return f(3);
  }
  static defaulted(x: number = this.s + 1): number {
    return x;
  }
  static chained(): number {
    return this.m() + this.k();
  }
}
class Sub extends Base {
  static fromSuper(): number {
    return super.s * 1000;
  }
}
class Keyed {
  static s: number = 1;
  static t: number = 2;
  static r(k: "s" | "t"): number {
    return this[k];
  }
}
class KeyedSub extends Keyed {}
class Counter {
  static count: number = 0;
  static inc(): number {
    this.count++;
    this.count += 2;
    return this.count;
  }
}
function main(): number {
  check(Base.m() === 112, 1);
  check(Sub.m() === 112, 2);
  check(Base.p === 11 && Sub.p === 11, 3);
  Sub.p = 15;
  check(Base.s === 5 && Base.p === 15, 4);
  check(Base.arrow() === 15, 5);
  check(Base.defaulted() === 6 && Sub.defaulted(9) === 9, 6);
  check(Sub.chained() === 220, 7);
  check(Counter.inc() === 3 && Counter.inc() === 6, 8);
  check(Keyed.r("s") === 1 && KeyedSub.r("t") === 2, 9);
  check(Sub.fromSuper() === 5000, 10);
  return failed;
}
