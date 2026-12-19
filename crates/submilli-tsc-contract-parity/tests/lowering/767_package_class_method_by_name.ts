// result: 0
// A `?.` or `!` call of a package's class's method beside other values
// (INT-087, I-437): the member read by name off whatever object the value
// is (the package's method on an instance of `Repository`, a property's
// function on another object, `undefined` where none is), called with the
// receiver; by name and by a key of several names. The pinned back end
// reads the package's method by name as `undefined` (SUB-2518).
import { Repository } from "submilli:git";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933) readonly: `Repository`'s `branches()` gives a mutable array
// of a wider element, absorbed into this one in the union (`array-invariance`).
type Branch = readonly { name: string }[];
type B = { branches?: () => Branch; remotes?: () => Branch };
function tested(u: Repository | B): number {
  return u.branches?.()?.length ?? -1;
}
function asserted(u: Repository | B): number {
  try {
    return u.branches!().length;
  } catch (e) {
    return e instanceof TypeError ? -2 : -3;
  }
}
function keyed(u: Repository | B, k: "branches" | "remotes"): number {
  return u[k]?.()?.length ?? -1;
}
function keyedAsserted(u: Repository | B, k: "branches" | "remotes"): number {
  return u[k]!().length;
}
function main(): number {
  const r = Repository.init("repo");
  const two: B = { branches: () => [{ name: "a" }, { name: "b" }], remotes: () => [{ name: "o" }] };
  check(tested({}) === -1, 1);
  check(tested(two) === 2, 2);
  check(asserted({}) === -2, 3);
  check(asserted(two) === 2, 4);
  check(keyed({}, "remotes") === -1, 5);
  check(keyed(two, "remotes") === 1, 6);
  check(keyedAsserted(two, "branches") === 2, 7);
  check(tested(r) === 0, 8);
  check(asserted(r) === 0, 9);
  check(keyed(r, "branches") === 0, 10);
  check(keyed(r, "remotes") === 0, 11);
  check(keyedAsserted(r, "remotes") === 0, 12);
  return failed;
}
