// result: 0
// trusts its guards: a `Sized` is whatever has a `length`
// Narrowing a value to an interface whose runtime test names carriers
// (INT-023): a type guard of `unknown`, a `typeof` test of a union with
// an interface, and an assignment that narrows a declared union, each
// with a string, an array or an object as the interface's value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Sized { readonly length: number }
function isSized(u: unknown): u is Sized {
  return typeof u === "string" || Array.isArray(u) || (typeof u === "object" && u !== null && "length" in u);
}
function size(u: unknown): number {
  if (isSized(u)) {
    return u.length;
  }
  return -1;
}
function either(v: Sized | number): number {
  return typeof v === "number" ? v : v.length;
}
function main(): number {
  check(size("abc") === 3, 1);
  check(size([1, 2]) === 2, 2);
  check(size({ length: 7 }) === 7, 3);
  check(size(5) === -1, 4);
  check(either("abcd") === 4, 5);
  check(either([1]) === 1, 6);
  check(either(9) === 9, 7);
  let s: Sized | number = 1;
  s = "abcde";
  check(s.length === 5, 8);
  return failed;
}
