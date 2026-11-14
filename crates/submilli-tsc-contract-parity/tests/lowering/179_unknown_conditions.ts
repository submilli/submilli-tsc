// result: 0
// A value of `unknown` as a condition and an operand of `&&`, `||` and
// `!` (row `unknown-condition`, O-15; INT-006), and narrowed by `typeof`
// and by a comparison with `null`: a parsed JSON text by its kind.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function text(x: unknown): string {
  if (x) {
    return String(x);
  }
  return "falsy";
}
function both(a: unknown, b: unknown): boolean {
  return !!(a && b);
}
function either(a: unknown, b: unknown): unknown {
  return a || b;
}
function notNullish(x: unknown): boolean {
  return x !== null && x !== undefined;
}
function parsed(text: string): number {
  const value = JSON.parse(text);
  if (typeof value === "number") {
    return value;
  }
  if (typeof value === "string") {
    return value.length;
  }
  if (typeof value === "boolean") {
    return value ? 1 : 0;
  }
  if (value === null) {
    return -1;
  }
  return -2;
}
function main(): number {
  check(text("a") === "a", 1);
  check(text(0) === "falsy", 2);
  check(text(12) === "12", 3);
  check(both(1, "a"), 4);
  check(!both(1, ""), 5);
  check(either(0, "b") === "b", 6);
  check(either("a", "b") === "a", 7);
  check(notNullish(0), 8);
  check(!notNullish(null), 9);
  check(!notNullish(undefined), 10);
  check(parsed("5") === 5, 11);
  check(parsed("\"abc\"") === 3, 12);
  check(parsed("true") === 1, 13);
  check(parsed("null") === -1, 14);
  check(parsed("[1]") === -2, 15);
  check(parsed("{}") === -2, 16);
  return failed;
}
