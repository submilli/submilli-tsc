// result: 1,2,2,20,2,1|true|23|22|33|CCC|8
// A field over a base's method (INT-070, CD-022's `over_prototype`): the
// instance's own property, found before the prototype's method by every
// read and call, the base's own `this.m()` too, but before it is defined
// (the base's constructor reads the prototype's); `super.m()` the base's;
// a parameter property over a method; a grandchild's field over a
// child's; through a union and an interface. (A field over an abstract
// accessor or method is refused: CD-030, `Proposed`.)
class B {
  before = 0;
  constructor() {
    this.before = this.m();
  }
  m(): number {
    return 1;
  }
  call(): number {
    return this.m() * 10;
  }
}
class D extends B {
  m = (): number => 2;
  post = this.m();
  viaSuper(): number {
    return super.m();
  }
}
class E {
  m(): number {
    return 3;
  }
}
interface HasM {
  m(): number;
}
function pick(u: D | E): number {
  return u.m();
}
class P extends B {
  constructor(public m: () => number) {
    super();
  }
}
class A1 {
  m(): string {
    return "A";
  }
}
class B1 extends A1 {
  m = (): string => "B";
}
class C1 extends B1 {
  m = (): string => "C";
}
function main(): string {
  const d = new D();
  const asBase: B = d;
  const first = [d.before, d.m(), asBase.m(), d.call(), d.post, d.viaSuper()].map(String).join(",");
  const i: HasM = d;
  const c1 = new C1();
  const a1: A1 = c1;
  const b1: B1 = c1;
  return [
    first,
    String(Object.hasOwn(d, "m")),
    String(pick(d) * 10 + pick(new E())),
    String(i.m() * 11),
    String(new P(() => 3).call() + 3),
    a1.m() + b1.m() + c1.m(),
    String(new P(() => 8).m()),
  ].join("|");
}
