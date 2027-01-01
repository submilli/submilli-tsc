// result: 0
// A generic function's or a generic interface's method's result that is
// a union of numbers or of booleans is in the primitive's own slot, not
// the erased one (INT-036: a cast of it from the erased slot gave a
// module the engine does not load); a union of strings, or of a number
// and a string, comes back erased and is cast.
interface Box<T> {
  level(side: 0 | 1): 1 | 2;
  get(): T;
}
function pick<T>(x: T, n: 0 | 1): 1 | 2 {
  return n === 0 ? 1 : 2;
}
function flag<T>(x: T): true | false {
  return x !== undefined;
}
function word<T>(x: T): "a" | "b" {
  return "b";
}
function either<T>(x: T): number | string {
  return 3;
}
function main(): number {
  if (pick("a", 1) !== 2 || pick(1, 0) !== 1) { return 1; }
  if (!flag(1)) { return 2; }
  if (word(1) !== "b") { return 3; }
  if (either("x") !== 3) { return 4; }
  const b: Box<string> = { level: (side: 0 | 1): 1 | 2 => (side === 0 ? 1 : 2), get: () => "s" };
  if (b.level(1) !== 2 || b.get() !== "s") { return 5; }
  return 0;
}
