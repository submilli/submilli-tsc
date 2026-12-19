// result: 0
// A base's static field written through `super` in a static member run on
// a class below an accessor of the name (INT-074, I-352): the class gets an
// own data property over the accessor, which it and its subclasses read
// from then on, and before which the accessor's halves run on it; a write
// through its name defines a subclass's own once one along the chain is
// present; a compound write reads the base's field; on the class that
// declares the accessor, JavaScript throws a `TypeError`; a copy's write
// through `this` of an accessor the running class declares runs its setter.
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
  static s: number = 1;
}
class B extends A {
  static put(v: number): void {
    super.s = v;
  }
  static bump(): void {
    super.s += 10;
  }
}
class C extends B {
  static k: number = 7;
  static get s(): number {
    return C.k;
  }
  static set s(v: number) {
    C.k = v * 2;
  }
}
class E extends C {}
class F extends E {}
class G {
  static s: number = 1;
  static setThis(v: number): void {
    this.s = v;
  }
}
// (PRF-020, D-933) `H`'s getter has its setter: a getter alone over the
// base's writable static field is row `readonly-member-view`'s error since
// PRF-020, so the copy's write through `this` reaches the setter.
class H extends G {
  static get s(): number {
    return 2;
  }
  static set s(v: number) {}
}
function main(): number {
  check(E.s === 7, 1);
  E.s = 4;
  check(C.k === 8 && E.s === 8, 2);
  E.put(3);
  check(E.s === 3 && C.s === 8 && F.s === 3, 3);
  E.s = 5;
  check(E.s === 5 && C.k === 8, 4);
  F.s = 6;
  check(F.s === 6 && E.s === 5, 5);
  F.bump();
  check(F.s === 11 && A.s === 1, 6);
  let threw = false;
  try {
    C.put(9);
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw && C.k === 8, 7);
  let getterOnly = false;
  try {
    H.setThis(5);
  } catch (e) {
    getterOnly = e instanceof TypeError;
  }
  G.setThis(4);
  check(!getterOnly && H.s === 2 && G.s === 4, 8);
  return failed;
}
