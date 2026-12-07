// result: 0 1 1 6 3
// A private name read, called and written on a receiver that is itself a
// private name's read of an intersection with the class (`u.#p.#x`, where
// `#p` is an `A & { k: number }`), of a receiver of the class, a subclass
// or a union of subclasses (INT-130, the rust review's round 2): each
// view of an intersection is a checked cast of its own, which the view of
// a nested access does not change.
class A {
  #x = 1;
  #p: (A & { k: number }) | null = null;
  #m(): number {
    return this.#x;
  }
  static link(a: A, d: A & { k: number }): void {
    a.#p = d;
  }
  static read(u: A & { k: number }): number {
    if (u.#p !== null) {
      return u.#p.#x;
    }
    return 0;
  }
  static readUnion(u: B | C): number {
    if (u.#p !== null) {
      return u.#p.#x;
    }
    return -1;
  }
  static call(u: B | C): number {
    if (u.#p !== null) {
      return u.#p.#m();
    }
    return -1;
  }
  static write(u: B | C): number {
    if (u.#p !== null) {
      u.#p.#x = 5;
      u.#p.#x += 1;
      return u.#p.#x;
    }
    return -1;
  }
}
class B extends A {}
class C extends A {}
class D extends A {
  k = 2;
}
function main(): string {
  const d = new D();
  const e = new D();
  const b = new B();
  const c = new C();
  A.link(e, d);
  A.link(b, d);
  A.link(c, new D());
  const before = A.read(d);
  const nested = A.read(e);
  const union = A.readUnion(c);
  const written = A.write(b);
  return `${before} ${nested} ${union} ${written} ${A.call(b) - A.readUnion(c) * 3}`;
}
