// result: 0
// A getter alone over a base's getter and setter (INT-067, D-428):
// JavaScript's property of the subclass has the getter alone, so a write
// of it (through the base's type, which TypeScript allows) throws a
// `TypeError` naming the class that declares the getter, a subclass's
// instance too; the base's setter is not reached. A class that declares
// both halves again is a pair.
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
  set g(v: number) {
    log += "A";
    this._g = v;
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
function write(a: A, v: number): string {
  try {
    a.g = v;
    return "wrote";
  } catch (e) {
    if (e instanceof TypeError) {
      return e.message;
    }
    return "other";
  }
}
function main(): number {
  check(write(new R(), 1) === "Cannot set property g of #<R> which has only a getter", 1);
  check(write(new S(), 2) === "Cannot set property g of #<R> which has only a getter", 2);
  check(write(new T(), 3) === "wrote" && log === "T", 3);
  check(write(new A(), 4) === "wrote" && log === "TA", 4);
  check(write(new R2(), 6) === "Cannot set property g of #<R2> which has only a getter", 6);
  const r = new R();
  check(r.g === 7 && r._g === 0, 5);
  return failed;
}
