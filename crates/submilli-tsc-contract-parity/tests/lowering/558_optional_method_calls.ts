// result: 0
// Methods called under `?.` (INT-062): `s?.toUpperCase()` calls the
// method of a value that may be nullish, and a chain's step after it reads
// the method's result.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function upper(s: string | undefined): string | undefined {
  return s?.toUpperCase();
}
function noNumbers(): number[] | null {
  return null;
}
function main(): number {
  check(upper("ab") === "AB", 1);
  check(upper(undefined) === undefined, 2);
  const xs: number[] | null = [1, 2, 3];
  check(xs?.map((x: number): number => x * 2).length === 3, 3);
  check(xs?.indexOf(2) === 1, 4);
  const none = noNumbers();
  check(none?.map((x: number): number => x * 2).length === undefined, 5);
  const m: Map<string, number> | undefined = new Map<string, number>([["a", 1]]);
  check(m?.get("a") === 1 && m?.has("b") === false, 6);
  const o: { inner: { s: string } } | undefined = { inner: { s: "x" } };
  check(o?.inner.s.toUpperCase() === "X", 7);
  // A method called with `?.()` on a value that has it.
  check("ab".toUpperCase?.() === "AB", 8);
  return failed;
}
