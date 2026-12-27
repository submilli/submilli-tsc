// result: 0
// Narrowed reads of the class members INT-066 lowers: a static read
// through the `this` of a static block and of a static field's
// initializer (held and narrowed, as `A.s`'s), a static accessor's
// property through it, a member of a `this` narrowed to a subclass and
// narrowed in turn, and a member of a union of classes of the global
// scope, read and written.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let seen = 0;
class S {
  static s: number | undefined = 1;
  static t: number | string = 2;
  static u: number = typeof this.t === "number" ? this.t + 1 : 0;
  static v: number | undefined = undefined;
  static get p(): number | undefined {
    return S.v;
  }
  static set p(n: number | undefined) {
    S.v = n;
  }
  static {
    if (this.s !== undefined) {
      seen += this.s + 1;
    }
    this.s = 4;
    seen += this.s * 10;
    this.p ??= 3;
    // (Read by another reference: `this.p` is a getter, which no write
    // narrows, row `getter-narrowing`, PRF-028.)
    const p = S.p;
    if (p) {
      seen += p * 100;
    }
  }
}
class A {
  kind(): number {
    if (this instanceof B) {
      if (this.b) {
        return this.b + 1;
      }
      this.b = 3;
      return this.b * 10;
    }
    return 0;
  }
}
class B extends A {
  b: number | undefined = 2;
  clear(): void {
    this.b = undefined;
  }
}
function bOf(x: B): number | undefined {
  return x.b;
}
function main(): number {
  check(seen === 342 && S.u === 3 && S.v === 3, 1);
  const b = new B();
  check(b.kind() === 3 && new A().kind() === 0, 2);
  const c = new B();
  c.clear();
  check(c.kind() === 30 && bOf(c) === 3, 3);
  const e: RangeError | TypeError = Math.random() > 2 ? new TypeError("t") : new RangeError("x");
  check(e.message === "x", 4);
  // (PRF-021, D-935) union-member-write: the member is written on each class
  // of the union, narrowed by `instanceof`.
  if (e instanceof RangeError) e.message = "y";
  else e.message = "y";
  let joined = "";
  for (const w of [e]) {
    joined += w.message;
  }
  check(joined === "y" && e.name === "RangeError", 5);
  return failed;
}
