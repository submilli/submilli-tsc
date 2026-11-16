// result: 0
// A narrowed path through a key that is an enum's member (INT-030): its
// step is the member's name, as TypeScript's accessed property name; and
// a write of a field of a class of the global scope's instance.
enum E {
  A = "a",
}
type O = { a?: number };
function f(o: O): number {
  if (o[E.A] !== undefined) {
    return o[E.A] + 1;
  }
  return -1;
}
function main(): number {
  if (f({ a: 1 }) !== 2) return 1;
  if (f({}) !== -1) return 2;
  const e = new Error("a");
  e.message = "bc";
  if (String(e) !== "Error: bc") return 3;
  return 0;
}
