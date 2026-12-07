// result: 0
// Auto-accessors and private names across a class chain (INT-130): a
// field that implements an abstract auto-accessor at a narrower type is
// the property's storage, and its read checks the value (the operator's
// O-163, row `field-redeclaration-narrowing`: check 2 states Submilli's
// `TypeError` where JavaScript reads the string); a subclass's static
// auto-accessor of the base's name, whose getter run through `super` on
// the subclass reads storage the subclass lacks (JavaScript's
// `TypeError`); and a private name read on an intersection of a type
// parameter with an object type.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throws(read: () => unknown): boolean {
  try {
    read();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}
abstract class Wide {
  abstract accessor x: number | string;
  setS(): void {
    this.x = "s";
  }
}
class Narrow extends Wide {
  x: number = 1;
}
class Top {
  static accessor s = 1;
}
class Below extends Top {
  static accessor s = 2;
  static g(): number {
    return super.s;
  }
}
class Holder {
  #x = 1;
  static f<T extends Holder>(o: T & { k: number }): number {
    return o.#x + o.k;
  }
}
class Keyed extends Holder {
  k = 2;
}
function main(): number {
  const n = new Narrow();
  check(n.x === 1, 1);
  n.setS();
  check(throws(() => n.x), 2);
  check(Top.s + Below.s === 3, 3);
  check(throws(() => Below.g()), 4);
  check(Holder.f(new Keyed()) === 3, 5);
  return failed;
}
