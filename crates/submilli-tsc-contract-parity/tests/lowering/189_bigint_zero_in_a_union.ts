// result: 0
// The truth of a value whose type is a union with `0n` (INT-006): `g && n`
// is `0n | number`, and `0n` is falsy. Until `3f7ba121` the back end took
// a bigint member of a union as truthy (row
// `bigint-zero-union-truthiness`, SUB-2294), and this script was in the
// ledger of upstream defects.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function f(g: bigint, n: number): string {
  if (g && n) {
    return "then";
  }
  return "else";
}
function h(g: bigint, n: number): string {
  return String(!(g && n));
}
function main(): number {
  check(f(BigInt(7), 1) === "then", 1);
  check(f(BigInt(7), 0) === "else", 2);
  check(f(BigInt(0), 1) === "else", 3);
  check(h(BigInt(0), 1) === "true", 4);
  check(h(BigInt(7), 1) === "false", 5);
  return failed;
}
