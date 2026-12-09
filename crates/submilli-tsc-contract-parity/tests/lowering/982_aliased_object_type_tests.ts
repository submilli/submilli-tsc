// result: 0
// SUB-2688 (INT-142's review, round 1): a checked cast to an object type
// reached through an alias tests the value as the object type itself does
// (I-673, D-784): TypeScript relates a string to `{ length: number }`
// however it is named. Each failing check prints its number.
type L = { length: number };
type Both = { length: number } & { a?: number };
function viaAlias(t: unknown): number { return (t as L).length; }
function viaReadonly(t: unknown): number { return (t as Readonly<{ length: number }>).length; }
function viaIntersection(t: unknown): number { return (t as Both).length; }
function main(): number {
  let failures = 0;
  const check = (n: number, run: () => number, expected: number): void => {
    let got = -1;
    try { got = run(); } catch (e) { got = -2; }
    if (got !== expected) { console.log(n); failures++; }
  };
  check(1, () => viaAlias("abc"), 3);
  check(2, () => viaReadonly("abcd"), 4);
  check(3, () => viaIntersection([1, 2]), 2);
  check(4, () => viaAlias({ length: 5 }), 5);
  return failures;
}
