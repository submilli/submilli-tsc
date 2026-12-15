// result: 0
// Unary `+` of a string and `-` of a `number | bigint` (INT-020):
// JavaScript's ToNumber and ToNumeric of the operand. Each failing check
// is printed. Until `00c48549` (INT-041's re-pin) the back end made a
// module that did not load (SUB-2375, row `unary-conversions`). Since
// PRF-003 `+` of another value and `-` of one that is no number or bigint
// (a boolean, a string, an array, an object) are row `unary-numeric`'s
// error, so this script runs the operands the profile accepts.
function id<T>(x: T): T { return x; }
function check(ok: boolean, label: string): number { if (!ok) { console.log(label); return 1; } return 0; }
function main(): number {
  let failed = 0;
  failed = failed + check(+id("4") === 4, "+string");
  failed = failed + check(+id(" 12 ") === 12, "+string with spaces");
  failed = failed + check(+id("") === 0, "+empty string");
  failed = failed + check(Number.isNaN(+id("x")), "+string of no number");
  const s: string | number = id("4");
  failed = failed + check(+s === 4, "+string|number");
  const n: number | bigint = id(3n);
  failed = failed + check(-n === -3n, "-number|bigint");
  const m: number | bigint = id(2);
  failed = failed + check(-m === -2, "-number|bigint of a number");
  return failed;
}
