// result: 0
// console: square:9
// console: circle:3
import { Shape, Square } from "@test/shapes";

class Circle extends Shape {
  constructor() {
    super("circle");
  }

  area(): number {
    return 3;
  }
}

function main(): number {
  const s: Shape = new Square(3);
  new Square(1);
  console.log(s.describe());
  console.log(new Circle().describe());
  if (!(s instanceof Square)) return 1;
  if (!(s instanceof Shape)) return 2;
  if (Square.made !== 2) return 3;
  Square.made = 10;
  Square.made += 1;
  new Square(2);
  if (Square.made !== 12) return 4;
  return 0;
}
