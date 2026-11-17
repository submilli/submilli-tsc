// result: 0
// Comparisons of values TypeScript compares that are not two numbers, two
// strings or two bigints (INT-020): JavaScript compares two strings as
// strings and anything else as numbers or bigints after converting them.
// Each failing check is printed. The back end at the pin makes a module
// that does not load (SUB-2374, in the ledger).
function id<T>(x: T): T { return x; }
function check(ok: boolean, label: string): number { if (!ok) { console.log(label); return 1; } return 0; }
function lt(u: number | string, s: string): boolean { return u < s; }
function main(): number {
  let failed = 0;
  failed = failed + check(id(1) < id(2n), "number < bigint");
  failed = failed + check(id(3n) > id(2), "bigint > number");
  failed = failed + check(lt(1, "2") && !lt(10, "9") && lt("a", "b"), "string | number < string");
  failed = failed + check(id(false) < id(true), "boolean < boolean");
  failed = failed + check(id([1]) < id([2]), "array < array");
  return failed;
}
