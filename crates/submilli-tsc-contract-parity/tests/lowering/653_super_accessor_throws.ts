// throws: RangeError: too big 12
// console: set 3
// A failing run through `super`'s accessor (INT-070, CD-021): the base's
// setter, called through `super`, throws after a write that it let pass.
class B {
  v = 0;
  get x(): number {
    return this.v;
  }
  set x(n: number) {
    if (n > 10) {
      throw new RangeError("too big " + String(n));
    }
    console.log("set " + String(n));
    this.v = n;
  }
}
class D extends B {
  override set x(n: number) {
    super.x = n * 3;
  }
  override get x(): number {
    return super.x;
  }
}
function main(): number {
  const d = new D();
  d.x = 1;
  d.x = 4;
  return d.x;
}
