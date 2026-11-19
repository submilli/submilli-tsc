// result: 0
// A member called by an element access with a literal key, as its
// property access is called (`s["toUpperCase"]()`), and a method under
// `!` whose receiver's values decide it (`v.toString!()`), the dispatch
// the call without `!` is (INT-042).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function upper(s: string): string {
  return s["toUpperCase"]();
}
function keyed(v: string | number): string {
  return v["toString"]();
}
type O = { g: (x: number) => number };
function fieldKey(o: O): number {
  return o["g"](4);
}
function template(xs: number[]): number {
  return xs[`indexOf`](3);
}
function parenthesized(s: string): string {
  return s[("trim")]();
}
function asserted(v: string | number): string {
  return v.toString!();
}
function keyedAsserted(s: string): string {
  return s["trim"]!();
}
let order = "";
function receiver(s: string): string {
  order = order + "r";
  return s;
}
function argument(n: number): number {
  order = order + "a";
  return n;
}
function main(): number {
  check(upper("ab") === "AB", 1);
  check(keyed(1) === "1", 2);
  check(keyed("a") === "a", 3);
  check(fieldKey({ g: (x: number) => x + 1 }) === 5, 4);
  check(template([1, 3]) === 1, 5);
  check(parenthesized(" x ") === "x", 6);
  check(asserted(12) === "12", 7);
  check(asserted("s") === "s", 8);
  check(keyedAsserted(" k ") === "k", 10);
  check(receiver("abc")["charAt"](argument(1)) === "b" && order === "ra", 9);
  return failed;
}
