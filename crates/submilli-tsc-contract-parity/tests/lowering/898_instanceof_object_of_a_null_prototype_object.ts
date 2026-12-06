// result: 0
// `x instanceof Object` of an object JavaScript makes with no prototype
// (INT-071, D-731; I-631, SUB-2652): a match's `groups` and `Object.groupBy`'s
// result do not reach `Object.prototype`, so the test is `false`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const groups: unknown = "abc".match(/(?<n>b)/)!.groups;
  // @ts-ignore
  check(!(groups instanceof Object), 1);
  const grouped: unknown = Object.groupBy([1, 2, 3], (x: number): string => (x % 2 ? "o" : "e"));
  // @ts-ignore
  check(!(grouped instanceof Object), 2);
  // @ts-ignore
  check({} instanceof Object, 3);
  return failed;
}
