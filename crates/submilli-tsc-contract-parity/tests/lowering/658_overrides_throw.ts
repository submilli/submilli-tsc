// throws: TypeError: no size yet
// console: 2|4
// A failing run through a field over a method and an abstract property's
// accessor (INT-070, CD-022, CD-023): the field's function, found before
// the prototype's method, runs; then the subclass's accessor that
// implements the abstract property throws.
class B {
  m(): number {
    return 1;
  }
  twice(): number {
    return this.m() * 2;
  }
}
class D extends B {
  m = (): number => 2;
}
abstract class Shape {
  abstract size: number;
  area(): number {
    return this.size * this.size;
  }
}
class Lazy extends Shape {
  get size(): number {
    throw new TypeError("no size yet");
  }
}
function main(): number {
  const d = new D();
  console.log(String(d.m()) + "|" + String(d.twice()));
  return new Lazy().area();
}
