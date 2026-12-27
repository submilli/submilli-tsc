// result: undefined
// A property narrowed to a class, then a call that stores an instance of
// another class of the same layout: JavaScript reads `undefined`, the
// member the instance lacks (PRF-034, row `stale-class-read`). The back
// end's check of the read goes by the layout (SUB-2824).
class A {
  constructor(public a: string) {}
}
class D {
  constructor(public d: string) {}
}
interface Box {
  v: A | D;
}
function swap(b: Box): void {
  b.v = new D("d");
}
function main(): string {
  const b: Box = { v: new A("a") };
  if (b.v instanceof A) {
    swap(b);
    return `${b.v.a}`;
  }
  return "no";
}
