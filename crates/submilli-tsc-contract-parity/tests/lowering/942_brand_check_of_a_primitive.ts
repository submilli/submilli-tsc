// result: true false false TE TE false TE TE false false
// A brand check (`#x in o`, `#s in o`) of a value TypeScript types as an
// object (`{}`, `{ length: number }`, `T extends {}`, and `object`, which
// TypeScript lets a `{}` holding a primitive be assigned to) that holds a
// primitive (D-234): JavaScript throws a `TypeError` where the value is a
// primitive and tests the brand otherwise, a function's and a byte array's
// too (INT-130, the behavior review's round 2 and its fix check).
interface HasLen {
  length: number;
}
class A {
  #x = 1;
  static #s = 1;
  static f(o: {}): boolean {
    return #x in o;
  }
  static g<T extends {}>(o: T): boolean {
    return #x in o;
  }
  static h(o: HasLen): boolean {
    return #x in o;
  }
  static s(o: {}): boolean {
    return #s in o;
  }
  static o(o: object): boolean {
    return #x in o;
  }
}
class B extends A {}
function t(f: () => boolean): string {
  try {
    return String(f());
  } catch (e) {
    return e instanceof TypeError ? "TE" : "other";
  }
}
function main(): string {
  const held: {} = 1;
  const laundered: object = held;
  return [
    t(() => A.f(new B())),
    t(() => A.g({})),
    t(() => A.h([1])),
    t(() => A.h("ab")),
    t(() => A.f(true)),
    t(() => A.s({})),
    t(() => A.s(1n)),
    t(() => A.o(laundered)),
    t(() => A.o(new Uint8Array(2))),
    t(() => A.o((): number => 1)),
  ].join(" ");
}
