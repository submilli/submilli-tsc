// result: 0
// A generic method and a generic call signature of the script's own
// interfaces, and a call signature that is a type guard (INT-036): each
// call passes the method's type arguments and carries its predicate. No
// value of the two generic ones can be made yet (a generic closure is
// INT-038's), so their functions are compiled and loaded, not run; the
// guard runs.
interface Picker {
  pick<T>(n: number, x: T): T;
}
interface Id {
  <T>(x: T): T;
}
interface IsText {
  (x: unknown): x is string;
}
function picked(p: Picker): number {
  return p.pick(1, "s").length + p.pick<number>(1, 2);
}
function same(id: Id): number {
  return id(1) + id<number>(2);
}
function size(is: IsText, v: unknown): number {
  return is(v) ? v.length : -1;
}
function main(): number {
  const is: IsText = (x: unknown): x is string => typeof x === "string";
  if (size(is, "abc") !== 3 || size(is, 4) !== -1) { return 1; }
  return 0;
}
