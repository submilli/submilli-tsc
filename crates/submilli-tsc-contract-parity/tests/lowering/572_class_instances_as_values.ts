// result: 0
// A script's class instance as a value (INT-024, D-414): of an interface
// it implements and of an object type, passed, returned, held in an
// array, a `Map` and an object literal, called through the interface;
// `this` read by an arrow function inside a method; an instance that is
// the same object read twice.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Shape {
  area(): number;
  readonly name: string;
}
class Rect implements Shape {
  readonly name: string = "rect";
  constructor(public w: number, public h: number) {}
  area(): number {
    return this.w * this.h;
  }
  scaled(by: number): number[] {
    return [1, 2].map((k) => this.w * by * k);
  }
}
function total(shapes: Shape[]): number {
  let sum = 0;
  for (const shape of shapes) {
    sum += shape.area();
  }
  return sum;
}
function width(o: { w: number }): number {
  return o.w;
}
function make(w: number): Rect {
  return new Rect(w, 2);
}
function main(): number {
  const r = make(3);
  check(total([r, new Rect(1, 1)]) === 7, 1);
  check(width(r) === 3, 2);
  const s: Shape = r;
  check(s.name === "rect" && s.area() === 6, 3);
  const scaled = r.scaled(2);
  check(scaled.length === 2 && scaled[0] === 6 && scaled[1] === 12, 4);
  const byName = new Map<string, Rect>();
  byName.set("a", r);
  const found = byName.get("a");
  check(found !== undefined && found.area() === 6, 5);
  const holder = { rect: r, count: 1 };
  holder.rect.w = 5;
  check(r.w === 5 && holder.rect.area() === 10, 6);
  const same = r;
  same.h = 3;
  check(r.h === 3 && r.area() === 15, 7);
  return failed;
}
