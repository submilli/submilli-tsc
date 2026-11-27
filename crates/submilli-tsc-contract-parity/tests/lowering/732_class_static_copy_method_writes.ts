// result: 0
// A write through `this` or `super` of a static member's copy that lands
// on a method of the class it runs on (INT-074, I-352): JavaScript's write
// replaces the class's own method (held in a static field of its own), and
// gives a class below that inherits the method an own property over it.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static f: () => number = (): number => 1;
  static put(): void {
    this.f = (): number => 3;
  }
  static call(): number {
    return this.f();
  }
}
class D extends B {
  static f(): number {
    return 2;
  }
}
class E extends D {}
class A {
  static g: () => number = (): number => 1;
}
class S extends A {
  static put(): void {
    super.g = (): number => 9;
  }
}
class T extends S {
  static g(): number {
    return 5;
  }
}
function main(): number {
  check(E.call() === 2 && D.call() === 2 && B.call() === 1, 1);
  E.put();
  check(E.f() === 3 && D.f() === 2 && E.call() === 3, 2);
  D.put();
  check(D.f() === 3 && B.f() === 1 && D.call() === 3, 3);
  check(T.g() === 5, 4);
  T.put();
  check(T.g() === 9 && A.g() === 1, 5);
  S.put();
  check(S.g() === 9 && A.g() === 1 && T.g() === 9, 6);
  return failed;
}
