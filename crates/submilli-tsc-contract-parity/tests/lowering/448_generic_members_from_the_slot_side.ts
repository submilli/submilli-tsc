// result: 20
// A slot that passes a value holding a generic function type into a
// function's parameter (a callee's bound, a spread's parameter), and
// spreads of operands in parentheses (INT-049, review round 9): where the
// parameter is of the same generic member, the value runs as it is, each
// call at its own type arguments. (Where the parameter is plain, the same
// flows are STC0036's, row `generic-value-conversions`.)
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
interface A0 {
  f: <T>(key: string) => T | undefined;
}
type G0 = {
  f: <U>(key: string) => U | undefined;
};
function bounded<X extends (t: A0) => number>(x: X, a: A0): number {
  return x(a);
}
function spread(g: (t: A0) => number, a: A0): number {
  return g(a);
}
function rest(...gs: G0[]): number {
  return gs[0].f<number>("s") ?? -100;
}
function main(): number {
  set("s", 5);
  const a: A0 = { f: load };
  const h = (t: G0): number => t.f<number>("s") ?? -100;
  const t: [(t: G0) => number, A0] = [h, a];
  const as: A0[] = [a];
  const gs: G0[] = [...(as)];
  return bounded(h, a) + spread(...t) + rest(...(as)) + (gs[0].f<number>("s") ?? -100);
}
