// result: true false TE false TE TE false false
// A brand check (`#x in o`, `#s in o`) of a value TypeScript types as an
// object (`{ readonly length: number }`, and `object`, which TypeScript lets such
// an interface holding a primitive be assigned to) that holds a primitive
// (D-234): JavaScript throws a `TypeError` where the value is a primitive
// and tests the brand otherwise, a function's and a byte array's too
// (INT-130, the behavior review's round 2 and its fix check). (A `{}` and
// a `T extends {}` operand are no `object` since PRF-004, row
// `empty-object-type`, O-26: their programs are rejected.)
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
interface HasLen {
  readonly length: number;
}
class A {
  #x = 1;
  static #s = 1;
  static h(o: HasLen): boolean {
    return #x in o;
  }
  static s(o: object): boolean {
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
  const held: HasLen = "ab";
  const laundered: object = held;
  return [
    t(() => A.o(new B())),
    t(() => A.h([1])),
    t(() => A.h("ab")),
    t(() => A.s(new B())),
    t(() => A.s(laundered)),
    t(() => A.o(laundered)),
    t(() => A.o(new Uint8Array(2))),
    t(() => A.o((): number => 1)),
  ].join(" ");
}
