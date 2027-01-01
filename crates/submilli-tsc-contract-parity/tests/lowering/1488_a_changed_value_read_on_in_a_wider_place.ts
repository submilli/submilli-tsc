// result: TypeError
// A predicate's call that stores an object with a method where it narrows
// `b.v` to a string, and the value read there given to a parameter of a
// wider type (PRF-411, D-1999): the read has JavaScript's value, and
// `p.w.toUpperCase()` on it, a later read, is a `TypeError` in JavaScript, as
// a function has no such method (row `stale-library-values`). The back end
// calls the string's method on the function's text.
type Named = { kind: "named"; w: string };
type Made = { kind: "made"; w: () => string };
type Box = { v: string | Made };
let change: () => void = () => {};
function isText(x: unknown): x is string {
  change();
  return typeof x === "string";
}
function shown(p: string | Named): string {
  return typeof p === "string" ? p : p.w.toUpperCase();
}
function main(): string {
  const b: Box = { v: "a" };
  change = () => {
    b.v = { kind: "made", w: () => "b" };
  };
  try {
    return isText(b.v) ? shown(b.v) : "no";
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "another";
  }
}
