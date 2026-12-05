// result: 0
// An element by a key of several names off a union of a type parameter's
// value whose bound is a class's instance and the class (`m[k]` of a `T |
// Set<string>`, `T extends Set<number>`, `k: "size" | "has"`; a script
// class's), read and tested (review round 3's fix check): each
// name's member, dispatched by the class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function kinds<T extends Set<number>>(m: T | Set<string>, k: "size" | "has"): string {
  return typeof m[k];
}
function truthy<T extends Map<string, number>>(m: T | Map<string, string>, k: "size" | "get"): number {
  return m[k] ? 1 : 0;
}
class D {
  size = 1;
  g = 2;
}
function read<T extends D>(m: T | D, k: "size" | "g"): number {
  return m[k];
}
function main(): number {
  check(kinds(new Set<string>(), "size") + kinds(new Set<number>(), "has") === "numberfunction", 1);
  check(truthy(new Map<string, number>([["a", 1]]), "size") === 1, 2);
  check(truthy(new Map<string, string>(), "size") === 0, 3);
  check(truthy(new Map<string, string>(), "get") === 1, 4);
  check(read(new D(), "size") + read(new D(), "g") === 3, 5);
  return failed;
}
