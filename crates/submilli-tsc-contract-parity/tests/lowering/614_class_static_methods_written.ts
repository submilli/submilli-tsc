// result: 0
// A static method written (INT-067, D-428): JavaScript's class property
// holds the written value from the write on, through the class and a
// subclass that has none of its own; written through a subclass, the
// subclass's own; the method's first value, read before, stays the
// function it was; a static initializer calls the method before any write.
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
function writeK(k: "sm" | "x"): void {
  K[k] = (): number => 2;
}
function writeMaybe(): void {
  D.maybe = (): number => 8;
}
function main(): number {
  const before = C.sm;
  check(C.k === 1 && C.sm() === 1 && D.sm() === 1 && before() === 1, 1);
  D.sm = (): number => 3;
  check(C.sm() === 1 && D.sm() === 3 && E.sm() === 3, 2);
  C.sm = (): number => 2;
  check(C.sm() === 2 && D.sm() === 3 && before() === 1, 3);
  const double = C.twice;
  C.twice = (n: number): number => n * 3;
  check(double(5) === 10 && C.twice(5) === 15 && E.twice(5) === 15, 4);
  [C.sm] = [(): number => 9];
  check(C.sm() === 9, 5);
  check(E.viaSuper() === 30, 8);
  writeK("sm");
  check(K.sm() === 2 && K.x() === 5, 9);
  check(C.maybe!() === 4, 6);
  writeMaybe();
  check(C.maybe!() === 4 && D.maybe!() === 8 && E.maybe?.() === 8, 7);
  return failed;
}
