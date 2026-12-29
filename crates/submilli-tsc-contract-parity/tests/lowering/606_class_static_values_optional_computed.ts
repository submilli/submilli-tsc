// result: 0
// A static method read as a value (through its class and a subclass,
// called later, passed as a callback); an optional method with a body
// and a bodyless one (absent until written: `in`, the keys and an
// optional call see no property, then the written one); members of computed names of
// literals (`["comp"]`, `[1]`, a template), read by name and by key.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class MathUtil {
  static double(x: number): number {
    return x * 2;
  }
  static sum(xs: number[]): number {
    return xs.reduce((a, b) => a + b, 0);
  }
}
class More extends MathUtil {}
class Shape {
  area?(): number {
    return 4;
  }
  hook?(): string;
  name: string = "s";
}
class Keys {
  ["comp"]: number = 1;
  [1](): number {
    return 7;
  }
  [`tmpl`]: string = "t";
  static ["sc"]: number = 3;
  static ["sm"](): number {
    return 9;
  }
  get ["g"](): number {
    return this.comp + 1;
  }
}
function apply(f: (x: number) => number, x: number): number {
  return f(x);
}
function main(): number {
  const d = MathUtil.double;
  check(d(4) === 8, 1);
  check([1, 2, 3].map(More.double).join() === "2,4,6", 2);
  check(apply(MathUtil.double, 5) === 10, 3);
  const s = (More).sum;
  check(s([1, 2]) === 3, 4);
  const chained = MathUtil?.["double"];
  check(chained(3) === 6, 12);
  const sh = new Shape();
  check(sh.area?.() === 4, 5);
  check(sh.hook === undefined && !("hook" in sh) && Object.keys(sh).join() === "name", 6);
  check(sh.hook?.() === undefined, 7);
  // ((PRF-024, D-949) method-slot-write: an assignment of the method is
  // rejected; `Object.assign` writes the instance's own property alike.)
  // (PRF-158) method-write-by-call: the source is held as an `object`,
  // whose type names no method.
  Object.assign(sh, { hook: () => "h" } as object);
  check(sh.hook?.() === "h" && "hook" in sh && sh.name === "s", 8);
  const k = new Keys();
  check(k.comp === 1 && k["comp"] === 1 && k[1]() === 7 && k.tmpl === "t", 9);
  check(Keys.sc === 3 && Keys.sm() === 9 && k.g === 2, 10);
  k.comp = 5;
  check(k["comp"] === 5 && Object.keys(k).join() === "comp,tmpl", 11);
  return failed;
}
