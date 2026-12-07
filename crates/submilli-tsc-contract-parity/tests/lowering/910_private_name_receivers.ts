// result: 0
// console: 1 1 6 1 1 0 1 -1 -1 1
// A private name's receiver of another type (INT-130): a union of
// subclasses, an intersection, a type parameter, a narrowed value, each
// viewed as the declaring class.
class A { #x = 1; static sum(o: A | B | C): number { return o.#x; } static inter(o: A & { k: number }): number { return o.#x + o.k; }
  static gen<T extends A>(t: T): number { return t.#x; }
  static narrow(o: A | string): number { if (typeof o !== "string") return o.#x; return 0; }
  static inst(o: unknown): number { if (o instanceof A) return o.#x; return -1; }
  static opt(o: A | undefined): number { return o === undefined ? -1 : o.#x; }
}
class B extends A { b = 2; }
class C extends A { c = 3; }
class AK extends A { k = 5; }
function main(): number {
  const ak = new AK();
  console.log(A.sum(new B()), A.sum(new C()), A.inter(ak), A.gen(new B()), A.narrow(new C()), A.narrow("s"), A.inst(new B()), A.inst(1), A.opt(undefined), A.opt(new A()));
  return 0;
}
