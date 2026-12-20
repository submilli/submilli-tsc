// result: 0
// Static methods (INT-067, D-428): a static method's value read through the
// class and a subclass that has none of its own is its function; a static
// initializer calls the method before the class's other statics; `super`
// of a subclass's static method calls the base's. A write of a static
// method is a method's, rejected since (PRF-024, D-949, row
// `method-slot-write`): a static field of a function type is written
// instead, the row's repair, and holds the written value from the write on.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  static k: number = C.sm();
  static sm(): number {
    return 1;
  }
  static twice(n: number): number {
    return n * 2;
  }
  static maybe?(): number {
    return 4;
  }
}
class D extends C {}
class E extends D {
  static viaSuper(): number {
    return super.sm() * 10;
  }
}
class K {
  static sm(): number {
    return 1;
  }
  static x: () => number = (): number => 5;
}
function main(): number {
  const before = C.sm;
  check(C.k === 1 && C.sm() === 1 && D.sm() === 1 && before() === 1, 1);
  const double = C.twice;
  check(double(5) === 10 && C.twice(5) === 10 && E.twice(5) === 10, 4);
  check(E.viaSuper() === 10, 8);
  const x = K.x;
  K.x = (): number => 6;
  check(K.sm() === 1 && K.x() === 6 && x() === 5, 9);
  check(C.maybe!() === 4 && D.maybe!() === 4 && E.maybe?.() === 4, 7);
  return failed;
}
