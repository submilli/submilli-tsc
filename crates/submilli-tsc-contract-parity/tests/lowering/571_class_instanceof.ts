// result: 0
// `instanceof` of a script's class and of a class of the global scope
// (INT-024, D-414), its narrowing of a union, and the members of an
// `Error`: `message`, `name` and `cause`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Circle {
  constructor(public radius: number) {}
  area(): number {
    return this.radius * this.radius * 3;
  }
}
class Square {
  constructor(public side: number) {}
  area(): number {
    return this.side * this.side;
  }
}
function areaOf(shape: Circle | Square | number): number {
  if (shape instanceof Circle) {
    return shape.area() + shape.radius;
  }
  if (shape instanceof Square) {
    return shape.area();
  }
  return shape;
}
function kind(value: unknown): string {
  if (value instanceof Circle) {
    return "circle";
  }
  if (value instanceof TypeError) {
    return "type-error:" + value.message;
  }
  if (value instanceof Error) {
    return "error:" + value.name;
  }
  return "other";
}
function main(): number {
  check(areaOf(new Circle(2)) === 14 && areaOf(new Square(3)) === 9 && areaOf(5) === 5, 1);
  check(kind(new Circle(1)) === "circle" && kind(new Square(1)) === "other", 2);
  check(kind(new TypeError("t")) === "type-error:t" && kind(new RangeError("r")) === "error:RangeError", 3);
  check(kind(1) === "other" && !(new Square(1) instanceof Circle), 4);
  const e = new Error("m", { cause: 7 });
  check(e.message === "m" && e.name === "Error" && e.cause === 7, 5);
  try {
    throw new RangeError("out");
  } catch (caught) {
    check(caught instanceof RangeError && caught.message === "out", 6);
  }
  const plain = new Error("p");
  check(plain.cause === undefined && plain.message.length === 1, 7);
  return failed;
}
