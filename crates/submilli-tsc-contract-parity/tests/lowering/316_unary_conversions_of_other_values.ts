// result: 0
// Unary `+` and `-` of a value that is no number (INT-020): JavaScript's
// ToNumber and ToNumeric of the operand. Each failing check is printed.
// Until `00c48549` (INT-041's re-pin) the back end made a module that did
// not load (SUB-2375, row `unary-conversions`).
function id<T>(x: T): T { return x; }
function check(ok: boolean, label: string): number { if (!ok) { console.log(label); return 1; } return 0; }
function main(): number {
  let failed = 0;
  failed = failed + check(+id(true) === 1, "+boolean");
  failed = failed + check(-id("3") === -3, "-string");
  failed = failed + check(-id(true) === -1, "-boolean");
  failed = failed + check(+id([5]) === 5, "+array");
  failed = failed + check(Number.isNaN(+id({})), "+object");
  failed = failed + check(Object.is(-id([]), -0), "-array");
  const u: string | number = id("4");
  failed = failed + check(-u === -4, "-string|number");
  const n: number | bigint = id(3n);
  failed = failed + check(-n === -3n, "-number|bigint");
  return failed;
}
