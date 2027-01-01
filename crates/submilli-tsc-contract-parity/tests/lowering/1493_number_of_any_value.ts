// result: 0
// `Number(value)` takes any value (SUB-2904, INT-545): `null` is 0, `undefined`
// `NaN`, and an object what its `valueOf`, then its `toString`, gives.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function numberOf(value: unknown): string {
  return String(Number(value));
}
function main(): number {
  check(numberOf(null) === "0", 1);
  check(numberOf(undefined) === "NaN", 2);
  check(numberOf([5]) === "5", 3);
  check(numberOf([]) === "0", 4);
  check(numberOf([1, 2]) === "NaN", 5);
  check(numberOf({}) === "NaN", 6);
  check(numberOf({ valueOf: (): number => 4 }) === "4", 7);
  check(numberOf(12n) === "12", 8);
  check(numberOf(" 0x10 ") === "16", 9);
  check(numberOf(true) === "1", 10);
  check(Number() === 0, 11);
  const maybe: number | null = JSON.parse("null") as number | null;
  check(Number(maybe) === 0, 12);
  const users: Record<string, string> = {};
  check(String(Number((!users["z"] && {}) || "s")) === "NaN", 13);
  return failed;
}
