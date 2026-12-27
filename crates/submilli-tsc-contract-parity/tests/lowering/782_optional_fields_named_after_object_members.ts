// result: 0
// An optional field named after a member every object inherits from
// `Object.prototype`, read off a plain object that has no own property of
// the name (INT-089, I-397): JavaScript reads the inherited member, whose
// type the prelude's `Object` declares. (A name it does not declare,
// `valueOf`, is row `optional-inherited-member-type`'s error, PRF-007.)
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
function main(): number {
  check(called({}) === "[object Object]", 1);
  check(called({ toString: () => "own" }) === "own", 2);
  return failed;
}
