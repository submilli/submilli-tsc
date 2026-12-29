// result: 0
// A falsy primitive held at an intersection with a type parameter (row
// `empty-object-route-truthiness`, O-190). The types say that the value may be
// falsy, so the tree is the plain `!` and both operands of `||`, and the
// value's truth is JavaScript's. A record, which takes no `{}` (row
// `routed-primitive-view`, O-597), is always truthy.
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
  return r || d ? "t" : "f";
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
  check(generic("") === "true", 5);
  check(bounded<number>(0, "d") === "d", 8);
  check(not({}) === "false" && cond({ a: 1 }) === "t", 6);
  check(or({}, "d") === "t", 3);
  check(and({ a: 1 }) === "7" && generic({ a: 1 }) === "false", 7);
  return failed;
}
