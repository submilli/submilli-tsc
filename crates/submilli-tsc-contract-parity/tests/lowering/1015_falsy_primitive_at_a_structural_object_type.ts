// result: 0
// A falsy primitive held at an object type that is no interface (an object
// type literal, an alias of one, a mapped type of `Number`): TypeScript
// assigns a `number` to `{ toFixed(d?: number): string }` and to
// `Readonly<Number>`, and a `string` to `{ readonly length: number }`; row
// `object-type-truthiness` (O-131) gives such a type `{}`'s facts, so the
// tree is the plain condition and both operands of `||` and `&&`. The
// value's truth is JavaScript's (found by PRF-016's round-2 behavior
// review; an interface's value is tested by `1014_…`).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Fixed = { toFixed(d?: number): string };
function cond(o: { toFixed(d?: number): string }): string {
  if (o) {
    return "t";
  }
  return "f";
}
function ternary(o: { toFixed(d?: number): string }): string {
  return o ? "t" : "f";
}
function not(o: { toFixed(d?: number): string }): string {
  return String(!o);
}
function alias(o: Fixed): string {
  return o ? "t" : "f";
}
// (PRF-020, D-933: `length` is readonly, O-22 rejects a string at a
// writable `length`.)
function or(o: { readonly length: number }, d: string): string {
  return String(o || d);
}
function and(o: { readonly length: number }, y: number): string {
  return String(o && y);
}
function readonlyCond(o: Readonly<Number>): string {
  if (o) {
    return "t";
  }
  return "f";
}
function readonlyNot(o: Readonly<Number>): string {
  return String(!o);
}
function partialOr(o: Partial<Number>, d: string): string {
  return String(o || d);
}
// (A cast to a type that names a type parameter takes a string, I-711.)
function castOr<T>(u: unknown, d: string): string {
  return String((u as { length: T }) || d);
}
export function main(): string {
  check(cond(0) === "f", 1);
  check(ternary(0) === "f", 2);
  check(not(0) === "true", 3);
  check(alias(0) === "f", 4);
  check(or("", "d") === "d", 5);
  check(and("", 7) === "", 6);
  check(readonlyCond(0) === "f", 7);
  check(readonlyNot(0) === "true", 8);
  check(partialOr(0, "d") === "d", 9);
  check(cond(1) === "t", 10);
  check(or("x", "d") === "x", 11);
  check(castOr<number>("", "d") === "d", 12);
  return String(failed);
}
