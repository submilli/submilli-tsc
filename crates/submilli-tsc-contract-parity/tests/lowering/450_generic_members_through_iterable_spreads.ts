// result: 15
// A spread of a `Set` and of a `Map` whose elements hold a generic
// function type, into an array literal and a call's rest parameter, at a
// slot of the same generic function type (INT-049, review round 12): each
// element is held as it is, each call at its own type arguments. (At a
// plain function type's slot the same flows are STC0036's, row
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
function rest(...gs: G0[]): number {
  return gs[0].f<number>("s") ?? -100;
}
function main(): number {
  set("s", 5);
  const a: A0 = { f: load };
  const s = new Set<A0>();
  s.add(a);
  const m = new Map<string, A0>();
  m.set("k", a);
  const gs: G0[] = [...s];
  const es: [string, G0][] = [...m];
  return (gs[0].f<number>("s") ?? -100) + (es[0][1].f<number>("s") ?? -100) + rest(...s);
}
