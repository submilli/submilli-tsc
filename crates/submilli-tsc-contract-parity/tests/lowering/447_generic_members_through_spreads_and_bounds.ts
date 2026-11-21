// result: 20
// A value that holds a generic function type, through a spread argument's
// elements and a callee's bound (an argument, and a literal argument as a
// whole), at a slot of the same generic function type (INT-049, review
// round 8): held as it is, each call at its own type arguments, which
// reach the body. (At a plain function type's slot the same flows are
// STC0036's, row `generic-value-conversions`.)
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
function fixed(b: G0): number {
  return b.f<number>("s") ?? -100;
}
function rest(...bs: G0[]): number {
  return bs[0].f<number>("s") ?? -100;
}
function bounded<X extends G0>(b: X): number {
  return b.f<number>("s") ?? -100;
}
function wrapped<X extends G0>(b: { p: X }): number {
  return b.p.f<number>("s") ?? -100;
}
function main(): number {
  set("s", 5);
  const a: A0 = { f: load };
  const t: [A0] = [a];
  return fixed(...t) + rest(...t) + bounded(a) + wrapped({ p: a });
}
