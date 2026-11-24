// result: 0
// A checked cast throws a catchable `TypeError` where the value is not of
// the cast's type (INT-023, the operator's O-40, row `checked-as`): each
// cast below is of a value of another type, and the script checks that
// each throws (`551_cast_fails_uncaught.ts` holds the error to a
// `TypeError`). JavaScript runs a TypeScript cast as nothing; O-40 makes
// the cast a run-time test.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Box = { v: number };
interface Sized { readonly length: number }
interface Named { name: string }
enum Color { Red, Green }
function throws(run: () => number): boolean {
  try {
    run();
    return false;
  } catch {
    return true;
  }
}
function main(): number {
  const text: unknown = "x";
  const num: unknown = 4;
  const obj: unknown = { v: "no" };
  check(throws(() => (text as number) + 1), 1);
  check(throws(() => (num as string).length), 2);
  check(throws(() => (obj as Box).v), 3);
  check(throws(() => (num as Sized).length), 4);
  check(throws(() => (obj as Named).name.length), 5);
  check(throws(() => (text as number[]).length), 6);
  check(throws(() => (num as "a" | "b").length), 7);
  check(throws(() => (num as [number, string])[0]), 8);
  const five: unknown = 5;
  check(throws(() => five as Color), 9);
  check(throws(() => (num as never) as number), 10);
  const wide: string | number = Number("1") > 0 ? "s" : 1;
  check(throws(() => (wide as number) + 1), 11);
  check(!throws(() => (num as number) + 1), 12);
  return failed;
}
