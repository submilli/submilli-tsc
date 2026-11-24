// result: 0
// console: arg 3
// console: base 6
// console: field
// console: derived 6
// console: base 1
// console: field
// console: derived 1
// `override` (INT-063) on a method, a field and an accessor; a derived
// constructor that runs statements before `super(...)`, calls it in one
// branch of an `if` or the other, and whose field initializers run when
// `super(...)` returns, before the rest of its body.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function log(s: string): number {
  console.log(s);
  return 0;
}
class Base {
  size: number;
  label: string = "base";
  constructor(size: number) {
    log("base " + size);
    this.size = size;
  }
  name(): string {
    return "base";
  }
  get kind(): string {
    return "b";
  }
}
class Derived extends Base {
  override label: string = "derived";
  mark: number = log("field");
  constructor(n: number, twice: boolean) {
    if (twice) {
      log("arg " + n);
      super(n * 2);
    } else {
      super(1);
    }
    log("derived " + this.size);
  }
  override name(): string {
    return "derived:" + super.name();
  }
  override get kind(): string {
    return "d";
  }
}
function main(): number {
  const d = new Derived(3, true);
  check(d.size === 6 && d.label === "derived", 1);
  check(d.name() === "derived:base", 2);
  check(d.kind === "d", 3);
  const e = new Derived(9, false);
  check(e.size === 1, 4);
  const b: Base = e;
  check(b.name() === "derived:base" && b.kind === "d" && b.label === "derived", 5);
  return failed;
}
