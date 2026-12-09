// result: 0
// A cast from `unknown` to an object type of a value that is no object
// but has its members (INT-023): a string, an array, a `RegExp` and a
// function all have the fields their object type names (and a match
// array, cast with no check where TypeScript proves it), and TypeScript
// lets each be one (`const s: { length: number } = "abc"`), so the
// checked cast passes them (O-40) and JavaScript reads the members. Since
// INT-142 the object type's test names the carriers TypeScript relates
// (I-673, D-784; SUB-2433 was ours, D-789), among them a match array's
// where no array carrier admits it (`{ index: number }`), which the back
// end at the pin tests by the object's `groups` (I-307, SUB-2466): in the
// ledger.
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
  const text: unknown = "abc";
  check((text as { length: number }).length === 3, 1);
  const list: unknown = [1, 2];
  check((list as { length: number }).length === 2, 2);
  const pattern: unknown = /ab/;
  check((pattern as { source: string }).source === "ab", 3);
  const add: unknown = (a: number, b: number): number => a + b;
  check((add as { length: number }).length === 2, 4);
  // A proven cast of a match array to an object type of its fields
  // (round 2): `Cast` with no check, which the back end tests too.
  const match = /b/.exec("abc")!;
  check((match as { index: number }).index === 1, 5);
  return failed;
}
