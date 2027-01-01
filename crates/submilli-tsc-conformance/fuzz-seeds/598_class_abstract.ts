// result: 0
// Abstract classes and members (INT-063): an abstract method a base's
// own method calls (a template method), an abstract getter each
// subclass implements, a concrete member of the abstract class, its
// constructor run through `super(...)`, values of the abstract class's
// type, an abstract class that extends another and leaves a member
// abstract, and `instanceof` of the abstract class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Shape {
  abstract get name(): string;
  created: number;
  constructor(created: number) {
    this.created = created;
  }
  abstract area(): number;
  describe(): string {
    return this.name + ":" + this.area();
  }
}
class Square extends Shape {
  get name(): string {
    return "square";
  }
  constructor(public side: number) {
    super(1);
  }
  area(): number {
    return this.side * this.side;
  }
}
abstract class Round extends Shape {
  abstract radius(): number;
  area(): number {
    return 3 * this.radius() * this.radius();
  }
}
class Circle extends Round {
  get name(): string {
    return "circle";
  }
  constructor(private r: number) {
    super(2);
  }
  radius(): number {
    return this.r;
  }
}
function total(shapes: Shape[]): number {
  let sum = 0;
  for (const s of shapes) {
    sum += s.area();
  }
  return sum;
}
function main(): number {
  const sq = new Square(2);
  const c = new Circle(1);
  check(sq.describe() === "square:4", 1);
  check(c.describe() === "circle:3", 2);
  check(total([sq, c]) === 7, 3);
  const s: Shape = c;
  check(s.name === "circle" && s.created === 2, 4);
  check(s instanceof Shape && s instanceof Round && !(s instanceof Square), 5);
  const r: Round = c;
  check(r.radius() === 1, 6);
  return failed;
}
