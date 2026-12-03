// result: 0
// console: 7
// A script whose declarations and members carry documentation comments
// (INT-118): each lowers with its `doc` and runs as it does without one.
// Every callable's doc names its parameters and its result, as the
// engine's `doc_consistency` asks.
let failed = 0;
/**
 * Records the check `id` that fails.
 *
 * @param ok Whether the check holds.
 * @param id The check's number.
 */
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
/** The base of the counts. */
const base = 10, other = 20;
/** A counter, rebound below. */
let counter = 0;
/** A pattern's first name. */
const { first, second } = { first: 1, second: 2 };
/**
 * Doubles a number.
 *
 * @param n The number.
 * @returns Its double.
 */
const twice = (n: number): number => n * 2;
/** A color. */
enum Color {
  /** The first. */
  Red = "red",
  Blue = "blue",
}
/** A size. */
enum Size {
  Small,
  /** The second. */
  Large,
}
/** An identifier. */
type Id = number;
/** A shape. */
interface Shape {
  /** Its name. */
  name: string;
  /**
   * Its area.
   *
   * @param scale The scale.
   * @returns The area.
   */
  area(scale: number): number;
}
interface Shape {
  /** Its sides. */
  sides: number;
}
/** A callable. */
interface Call {
  /**
   * Calls it.
   *
   * @param x The argument.
   * @returns The result.
   */
  (x: number): number;
}
/** A square. */
export class Square implements Shape {
  /** Its name. */
  name = "square";
  /** Its sides. */
  sides = 4;
  /** How many were made. */
  static made = 0;
  /**
   * Makes one.
   *
   * @param side The side.
   */
  constructor(public side: number) {
    Square.made++;
  }
  /**
   * Its area.
   *
   * @param scale The scale.
   * @returns The area.
   */
  area(scale: number): number {
    return this.side * this.side * scale;
  }
  /** Its perimeter. */
  get perimeter(): number {
    return this.side * 4;
  }
  /**
   * Makes a unit square.
   *
   * @returns The square.
   */
  static unit(): Square {
    return new Square(1);
  }
}
/**
 * The entry point.
 *
 * @returns The first failed check, or 0.
 */
function main(): number {
  /** A local. */
  const local = 3;
  /** A local pattern's first name. */
  let [, b] = [5, 6];
  /** A nested function. */
  function inner(x: number): number {
    return x + local;
  }
  check(base + other === 30, 1);
  counter = counter + 1;
  check(counter === 1, 2);
  check(first + second === 3, 3);
  check(twice(4) === 8, 4);
  check(Color.Red === "red" && Size.Large === 1, 5);
  const id: Id = 7;
  check(id === 7, 6);
  const square = new Square(2);
  const shape: Shape = square;
  console.log(shape.area(1) + Square.unit().sides - 1);
  check(shape.area(2) === 8 && square.perimeter === 8 && shape.name === "square", 8);
  check(Square.made === 2, 9);
  const call: Call = (x: number): number => x - 1;
  check(call(1) === 0, 10);
  check(inner(b) === 9, 11);
  switch (b - local) {
    case 3:
      /** A case block's local. */
      let k = 12;
      check(k === 12, 12);
      break;
    case 4:
      k = 0;
      break;
  }
  return failed;
}
