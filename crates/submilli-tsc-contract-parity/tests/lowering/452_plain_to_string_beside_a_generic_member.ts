// result: 8
// A value holding a generic member beside a plain `toString` (INT-049,
// D-339, review round 14): a template's span calls the plain `toString`
// on its own, and the generic member's call passes its type arguments.
// (A `toString`, `valueOf`, `toLocaleString` or `toJSON` of a generic
// function type is refused at its type: the runtime would call it with no
// type arguments.)
import { get, set } from "submilli:session";
function load<T>(key: string): T | undefined {
  return get<T>(key);
}
function pstr(): string {
  return "abc";
}
function main(): number {
  set("s", 5);
  const o = { toString: pstr, f: load };
  return `${o}`.length + (o.f<number>("s") ?? -100);
}
