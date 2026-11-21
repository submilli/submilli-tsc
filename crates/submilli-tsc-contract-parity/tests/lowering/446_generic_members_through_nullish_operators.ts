// result: 15
// A value that holds a generic function type, through `??`, `!` and `||`
// at a slot of the same generic function type (INT-049, review round 7):
// held as it is, each call at its own type arguments, which reach the body.
// (At a plain function type's slot the same flows are STC0036's, row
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
function nullish(x: A0 | undefined, z: G0): G0 {
  return x ?? z;
}
function bang(x: A0 | undefined): G0 {
  return x!;
}
function or(x: A0 | 0, z: G0): G0 {
  return x || z;
}
function main(): number {
  set("s", 5);
  const a: A0 = { f: load };
  const one = nullish(a, a).f<number>("s") ?? -100;
  const two = bang(a).f<number>("s") ?? -100;
  const three = or(a, a).f<number>("s") ?? -100;
  return one + two + three;
}
