// result: 15
// Flows the lowering recognizes under its fail-safe default (INT-049,
// D-339): a tuple literal spread as arguments, whose elements reach the
// rest parameter one by one; a literal of no contextual type spread into
// another, held at the outer literal's element type; a shorthand property
// of no contextual type. Each holds a generic member at a slot of the
// same generic member, as it is, and each call passes its own type
// arguments. (At a plain member's slot each flow is refused, never run
// with no type arguments.)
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
  const ws: G0[] = [...[a]];
  const o = { a };
  return rest(...[a]) + (ws[0].f<number>("s") ?? -100) + (o.a.f<number>("s") ?? -100);
}
