// result: 0
// Object.hasOwn of an own property of a host value, of a constructor and
// of a function: `log` is an own property of `console`, `MAX_VALUE` of
// `Number`, `name` of every function. Upstream defect, row
// `has-own-host-values`: the back end finds only the string's `length`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function f(n: number): number {
  return n;
}
function main(): number {
  check(Object.hasOwn("abc", "length"), 1);
  check(Object.hasOwn(console, "log"), 2);
  check(Object.hasOwn(Number, "MAX_VALUE"), 3);
  check(Object.hasOwn(f, "name"), 4);
  return failed;
}
