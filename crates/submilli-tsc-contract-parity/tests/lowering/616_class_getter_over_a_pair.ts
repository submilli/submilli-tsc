// result: 0
// A getter alone over a base's getter (INT-067, D-428): JavaScript's
// property of the subclass has the subclass's getter alone, a subclass's
// instance too; a class that declares both halves again is a pair, whose
// setter a write reaches. (PRF-020, D-933: a getter alone over a base's
// getter and setter, written through the base's type as TypeScript
// allows, is row `readonly-member-view`'s error since PRF-020, so the base
// declares its getter alone; the `TypeError` of a write through a cast is
// I-802's, an upstream note: the pinned back end writes a field there.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
class A {
  _g = 0;
  get g(): number {
    return this._g;
  }
}
class R extends A {
  get g(): number {
    return 7;
  }
}
class S extends R {}
class R2 extends R {
  get g(): number {
    return 9;
  }
}
class T extends R {
  get g(): number {
    return 8;
  }
  set g(v: number) {
    log += "T";
  }
}
function write(t: T, v: number): string {
  t.g = v;
  return "wrote";
}
function main(): number {
  check(new R().g === 7, 1);
  check(new S().g === 7, 2);
  const t = new T();
  check(write(t, 3) === "wrote" && log === "T" && t.g === 8, 3);
  check(new A().g === 0, 4);
  check(new R2().g === 9, 6);
  const r = new R();
  check(r.g === 7 && r._g === 0, 5);
  return failed;
}
