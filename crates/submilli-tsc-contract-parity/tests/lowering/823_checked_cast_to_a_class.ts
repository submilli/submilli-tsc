// result: 0
// A checked cast to a class target is tested by the class's `InstanceOf`
// (D-662, INT-120): an instance of the class or of a subclass passes, a
// built-in error caught as `unknown` too.
class Shape { constructor(readonly sides: number) {} }
class Square extends Shape { constructor(readonly side: number) { super(4); } }
class Box<T> { constructor(readonly value: T) {} }
function sides(u: unknown): number { return (u as Shape).sides; }
function boxed(u: unknown): number { return (u as Box<number>).value; }
function message(run: () => void): string {
  try { run(); } catch (e) { return (e as Error).message; }
  return "none";
}
function main(): number {
  if (sides(new Shape(3)) !== 3) { return 1; }
  if (sides(new Square(2)) !== 4) { return 2; }
  if (boxed(new Box(9)) !== 9) { return 3; }
  if (message(() => { throw new Error("boom"); }) !== "boom") { return 4; }
  if (message(() => { throw new RangeError("range"); }) !== "range") { return 5; }
  if (message(() => { JSON.parse("{"); }).length === 0) { return 6; }
  return 0;
}
