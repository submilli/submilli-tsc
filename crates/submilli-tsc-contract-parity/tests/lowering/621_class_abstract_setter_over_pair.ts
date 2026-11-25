// result: 0
// An abstract setter over a base's pair (INT-068, row
// `accessor-half-redefinition`, O-156: it hides nothing, as JavaScript's
// class defines no property for an abstract member): a read through the
// base's type reaches the implementing class's getter, where
// the implementing class declares both halves.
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
  v = 1;
  get g(): number {
    return this.v;
  }
  set g(n: number) {
    this.v = n;
  }
}
abstract class S extends A {
  abstract override set g(n: number);
}
class T extends S {
  override get g(): number {
    return this.v + 100;
  }
  override set g(n: number) {
    this.v = n * 2;
  }
}
function main(): number {
  const t = new T();
  const a: A = t;
  check(a.g === 101, 1);
  a.g = 5;
  check(t.v === 10, 2);
  check(a.g === 110, 3);
  const s: S = t;
  s.g = 1;
  check(t.g === 102, 4);
  return failed;
}
