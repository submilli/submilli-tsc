import { Shape } from "./shape";

export class Square extends Shape {
  static made: number = 0;
  side: number;

  constructor(side: number) {
    super("square");
    this.side = side;
    Square.made = Square.made + 1;
  }

  area(): number {
    return this.side * this.side;
  }
}
