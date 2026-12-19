// result: 0
// Abstract methods and accessors (INT-071, CD-030, SUB-2507): the
// contract's `abstract_member` defines nothing on the prototype, as
// JavaScript's class has no member for one. A subclass implements one by
// a method, an accessor, a field holding a function, a field of an
// accessor's type or a parameter property; a call of a method a field
// implements, made in the base's constructor before the field is set,
// throws a `TypeError`; a read of an accessor re-declared abstract over a
// base's finds the base's; `abstract m?(): T` declares an optional
// property.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Shape {
  abstract area(): number;
  twice(): number {
    return this.area() * 2;
  }
}
class Sq extends Shape {
  side = 3;
  area = (): number => this.side * this.side;
}
class P extends Shape {
  constructor(public area: () => number) {
    super();
  }
}
class Circle extends Shape {
  area(): number {
    return 7;
  }
}
abstract class B {
  abstract get x(): number;
  read(): number {
    return this.x;
  }
}
class C extends B {
  x = 5;
}
class A0 {
  get x(): number {
    return 1;
  }
}
abstract class B0 extends A0 {
  abstract override get x(): number;
  seen: number;
  constructor() {
    super();
    this.seen = this.readX();
  }
  readX(): number {
    return this.x;
  }
}
class C0 extends B0 {
  x = 5;
}
abstract class B2 {
  abstract f(): number;
  early: string;
  constructor() {
    let r = "";
    try {
      r = String(this.f());
    } catch (e) {
      r = e instanceof TypeError ? "TypeError" : "other";
    }
    this.early = r;
  }
}
class C2 extends B2 {
  f = (): number => 3;
}
abstract class B3 {
  abstract get v(): number;
  abstract set v(x: number);
  bump(): number {
    this.v = this.v + 1;
    return this.v;
  }
}
class C3 extends B3 {
  v = 10;
}
class D3 extends B3 {
  _v = 20;
  get v(): number {
    return this._v;
  }
  set v(x: number) {
    this._v = x;
  }
}
function areaOf(s: Shape): number {
  return s.area();
}
abstract class Opt {
  abstract m?(): number;
  run(): number {
    return this.m?.() ?? 9;
  }
}
class OptC extends Opt {
  m?: () => number = (): number => 1;
}
abstract class Plain {
  abstract m(): number;
  abstract get x(): number;
  run(): number {
    return this.m() + this.x;
  }
}
class PlainC extends Plain {
  m(): number {
    return 2;
  }
  get x(): number {
    return 3;
  }
}
// (PRF-020, D-933) `A1`'s `x` is a getter alone (its setter, which nothing
// ran, is removed): a getter alone below a writable accessor is rejected
// (`readonly-member-view`). The write that throws is made through a cast.
class A1 {
  v: number = 1;
  get x(): number {
    return this.v;
  }
  m(): string {
    return "A.m";
  }
}
abstract class B1 extends A1 {
  abstract get x(): number;
  abstract m(): string;
}
class C1 extends B1 {
  get x(): number {
    return 7;
  }
  m(): string {
    return "C.m";
  }
}
class D1 extends B1 {
  x: number = 3;
  m = (): string => "D.m";
}
abstract class Shape2 {
  abstract get area(): number;
  abstract set area(v: number);
  abstract name(prefix?: string, ...rest: number[]): string;
  describe(): string {
    return this.name("s") + ":" + this.area;
  }
}
class Sq2 extends Shape2 {
  side: number = 2;
  get area(): number {
    return this.side * this.side;
  }
  set area(v: number) {
    this.side = v;
  }
  name(prefix: string = "p", ...rest: number[]): string {
    return prefix + rest.length;
  }
}
class Held extends Shape2 {
  area: number = 5;
  name = (prefix?: string, ...rest: number[]): string => (prefix ?? "none") + "!" + rest.length;
}
abstract class Mid extends Shape2 {
  abstract extra(): number;
}
class Leaf extends Mid {
  constructor(public area: number) {
    super();
  }
  name(prefix?: string, ...rest: number[]): string {
    return "leaf";
  }
  extra(): number {
    return this.area + 1;
  }
}
function main(): number {
  check(new Sq().twice() === 18, 1);
  check(new P(() => 1).twice() === 2, 2);
  check(new Circle().twice() === 14, 3);
  check(new C().read() === 5, 4);
  const c0 = new C0();
  check(c0.seen === 1, 5);
  check(c0.x === 5, 6);
  const c2 = new C2();
  check(c2.early === "TypeError", 7);
  check(c2.f() === 3, 8);
  check(new C3().bump() === 11, 9);
  check(new D3().bump() === 21, 10);
  check(areaOf(new Sq()) === 9, 11);
  check("area" in new Sq(), 13);
  const o = new OptC();
  check(o.run() === 1, 14);
  delete o.m;
  check(o.run() === 9, 15);
  const b: Plain = new PlainC();
  check(b.run() === 5 && "m" in b, 16);
  const c1 = new C1();
  check(c1.x === 7 && c1.m() === "C.m", 17);
  let threw = false;
  try {
    const a = c1 as { x: number };
    a.x = 5;
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw, 18);
  const d1 = new D1();
  check(d1.x === 3, 19);
  d1.x = 9;
  check(d1.x === 9 && d1.m() === "D.m" && d1.v === 1, 20);
  const a1: A1 = d1;
  check(a1.m() === "D.m", 21);
  const s: Shape2 = new Sq2();
  check(s.describe() === "s0:4", 22);
  s.area = 3;
  check(s.area === 9, 23);
  const h: Shape2 = new Held();
  check(h.describe() === "s!0:5", 24);
  h.area = 6;
  check(h.describe() === "s!0:6", 25);
  const l = new Leaf(4);
  check(l.describe() === "leaf:4" && l.extra() === 5, 26);
  check(Object.keys(l).join(",") === "area", 27);
  check("area" in h, 28);
  check(s instanceof Shape2 && h instanceof Shape2 && l instanceof Mid, 29);
  return failed;
}
