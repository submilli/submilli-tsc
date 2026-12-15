// result: 0
// `a && b` whose left operand may be falsy where the pin gives its type no
// falsy part (row `and-falsy-operand`, O-129, PRF-016): a type parameter's
// value, `{}`, a string mapping, an intersection with a primitive, and a
// `number`, whose `NaN` the pin's `0` leaves out. In `submilli` mode the
// expression has both operands' types, so the left operand's falsy value
// is a value of the tree's type. The programs the row recorded (its
// detector's `tests/causes/and-falsy-operand/` until PRF-016), each
// declared at the type the row gives (the pin's narrower type is a type
// error there), and I-158's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function nan(n: number, s: string): string | number {
  const r = n && s;
  if (r === 0) {
    return "zero";
  }
  return r;
}
function intersection(x: string & {}, y: number): (string & {}) | number {
  return x && y;
}
function mapping(x: Uppercase<string>, y: number): Uppercase<string> | number {
  return x && y;
}
function inAnOr<T>(t: T, lit: 0 | 1, d: 0 | 1): string {
  return String((t && lit) || d);
}
function both<T>(x: T, y: number): string {
  if (x && y) {
    return "yes";
  }
  return "no";
}
function unknownOr(sn: string | null, u: unknown): string {
  if ((u || sn) && sn !== null) {
    return "then";
  }
  return "else";
}
function value<T>(x: T, y: number): string {
  const v = x && y;
  return String(v);
}
function empty(e: {}, y: number): string {
  let a: {} = e;
  a &&= y;
  return String(a);
}
// (I-158: `a` is `(T & false) | (T & true)`, whose `false` the pin's
// falsy part left out; the back end refused the tree's `number`.)
function narrowed<T>(a: T, c: number): string {
  if (typeof a === "boolean") {
    return String((a && c) || (c || a));
  }
  return "";
}
function main(): number {
  check(String(nan(0 / 0, "x")) === "NaN", 1);
  check(nan(0, "x") === "zero", 2);
  check(nan(1, "x") === "x", 3);
  check(intersection("", 1) === "", 4);
  check(intersection("a", 1) === 1, 5);
  check(mapping("", 1) === "", 6);
  check(mapping("A", 1) === 1, 7);
  check(inAnOr(false, 1, 1) === "1", 8);
  check(inAnOr(true, 0, 1) === "1", 9);
  check(inAnOr("s", 1, 0) === "1", 10);
  check(both(null, 7) === "no", 11);
  check(both(0, 7) === "no", 12);
  check(both("x", 7) === "yes", 13);
  check(unknownOr("", "") === "else", 14);
  check(unknownOr("a", 0) === "then", 15);
  check(value(null, 7) === "null", 16);
  check(value(0, 7) === "0", 17);
  check(value("", 7) === "", 18);
  check(value(true, 7) === "7", 19);
  check(empty(0, 5) === "0", 20);
  check(empty("", 5) === "", 21);
  check(empty(3, 5) === "5", 22);
  check(narrowed(true, 0) === "true", 23);
  check(narrowed(false, 0) === "false", 24);
  check(narrowed(true, 3) === "3", 25);
  check(narrowed("s", 3) === "", 26);
  return failed;
}
