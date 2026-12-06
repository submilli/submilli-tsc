// result: 0
// `super.m<…>(…)` of a method with type parameters of its own (INT-071,
// CD-026, SUB-2501): the call's type arguments, written or inferred,
// reach the method's body, whose cast to its type parameter tests the
// value; through a literal key, in a generic class and from a generic
// method, and a static method's. A cast to a type parameter is checked
// by the operator's O-40 (row `checked-as`); JavaScript runs each cast
// as nothing, so checks 2 and 9 state Submilli's result (a `TypeError`
// of the value the type argument does not hold), which shows that the
// type arguments reached the body.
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
  parse<U>(s: string): U {
    const u: unknown = JSON.parse(s);
    return u as U;
  }
  pair<T, U>(a: T, b: U): [T, U] {
    return [a, b];
  }
  same<T>(x: T): T {
    return x;
  }
}
class B extends A {
  run(): number {
    return super.parse<number>("3");
  }
  bad(): string {
    return super.parse<string>("4");
  }
  override pair<T, U>(a: T, b: U): [T, U] {
    const [x, y] = super.pair(a, b);
    return [x, y];
  }
  inferred(): string {
    return super.same("s") + super.same<number>(2);
  }
  through<V>(v: V): V {
    return super.same(v);
  }
  keyed(): number {
    return super["same"](7);
  }
}
class G<W> extends A {
  constructor(public w: W) {
    super();
  }
  held(): W {
    return super.same(this.w);
  }
}
class S {
  static make<T>(x: T): T[] {
    return [x];
  }
  static cast<U>(x: unknown): U {
    return x as U;
  }
}
class S2 extends S {
  static two(): number {
    return super.make<number>(2).length + super.make("a").length;
  }
  static bad(): string {
    return super.cast<string>(5);
  }
}
class D {
  same<T>(x: T): T {
    return x;
  }
  dflt<T = string>(x?: T): number {
    return x === undefined ? 1 : 2;
  }
}
// In a field's initializer, a constructor, a getter and an arrow of a
// method, and of a type parameter with a default.
class E extends D {
  f = super.same<number>(3);
  n: number;
  constructor() {
    super();
    this.n = super.same(4);
  }
  get g(): string {
    return super.same("g");
  }
  arrow(): number {
    const run = (): number => super.same<number>(5);
    return run();
  }
  d(): number {
    return super.dflt() * 10 + super.dflt<number>(1);
  }
}
function main(): number {
  const b = new B();
  check(b.run() === 3, 1);
  let threw = false;
  try {
    b.bad();
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw, 2);
  const [x, y] = b.pair(1, "a");
  check(x === 1 && y === "a", 3);
  check(b.inferred() === "s2", 4);
  check(b.through(true) === true, 5);
  check(b.keyed() === 7, 6);
  check(new G("w").held() === "w", 7);
  check(S2.two() === 2, 8);
  threw = false;
  try {
    S2.bad();
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw, 9);
  const e = new E();
  check(e.f === 3, 10);
  check(e.n === 4, 11);
  check(e.g === "g", 12);
  check(e.arrow() === 5, 13);
  check(e.d() === 12, 14);
  return failed;
}
