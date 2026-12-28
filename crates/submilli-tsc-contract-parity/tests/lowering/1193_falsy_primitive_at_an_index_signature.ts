// result: 0
// A falsy primitive that reached an object type through `{}` (row
// `empty-object-route-truthiness`, O-190): TypeScript assigns a primitive to
// `{}`, and `{}` to a type of index signatures; and one held at an
// intersection with a type parameter. The types say that the value may be
// falsy, so the tree is the plain `!`, condition and both operands of `||`
// and `&&`, and the value's truth is JavaScript's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function not(r: Record<string, unknown>): string {
  return String(!r);
}
function cond(r: { [k: string]: number }): string {
  if (r) {
    return "t";
  }
  return "f";
}
function or(r: Record<string, number>, d: string): string {
  return String(r || d);
}
function and(r: Record<string, number>): string {
  return String(r && 7);
}
function generic<T>(x: T & { a?: number }): string {
  return String(!x);
}
function bounded<T extends {}>(x: T & { a?: number }, d: string): string {
  return String(x || d);
}
function main(): number {
  const zero: {} = 0;
  const empty: {} = "";
  check(not(zero) === "true", 1);
  check(cond(zero) === "f", 2);
  check(or(empty, "d") === "d", 3);
  check(and(zero) === "0", 4);
  check(generic("") === "true", 5);
  check(bounded<number>(0, "d") === "d", 8);
  check(not({}) === "false" && cond({ a: 1 }) === "t", 6);
  check(and({ a: 1 }) === "7" && generic({ a: 1 }) === "false", 7);
  return failed;
}
