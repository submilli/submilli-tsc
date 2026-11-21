// result: 15
// An `||` or a `??` whose type TypeScript takes from its left operand alone
// (an object), of a value that holds a generic function type, at a slot of
// the same generic function type (INT-049, review round 11): the operand
// is held as it is, each call at its own type arguments. (At a plain
// function type's slot the same flows are STC0036's, row
// `generic-value-conversions`.)
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
interface A0 {
  f: <T>(key: string) => T | undefined;
}
interface G0 {
  f: <U>(key: string) => U | undefined;
}
function or(a: A0): G0 {
  return a || a;
}
function nullish(a: A0, b: A0): G0 {
  return a ?? b;
}
function main(): number {
  set("s", 5);
  const a: A0 = { f: load };
  const w: G0 = a || a;
  return (or(a).f<number>("s") ?? -100) + (nullish(a, a).f<number>("s") ?? -100) + (w.f<number>("s") ?? -100);
}
