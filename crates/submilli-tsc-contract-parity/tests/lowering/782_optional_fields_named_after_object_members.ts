// result: 0
// An optional field named after a member every object inherits from
// `Object.prototype`, read off a plain object that has no own property of
// the name (INT-089, I-397): JavaScript reads the inherited member.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function called(h: { toString?: () => string }): string | undefined {
  return h.toString?.();
}
function kind(h: { valueOf?: () => unknown }): string {
  return typeof h.valueOf;
}
function main(): number {
  check(called({}) === "[object Object]", 1);
  check(called({ toString: () => "own" }) === "own", 2);
  check(kind({}) === "function", 3);
  return failed;
}
