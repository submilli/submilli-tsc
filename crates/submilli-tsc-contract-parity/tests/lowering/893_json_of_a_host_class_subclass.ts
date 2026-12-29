// result: 0
// `JSON.stringify` of an instance of a subclass of a class the host makes
// the objects of (INT-071; I-623, SUB-2599): its own fields, as of any
// object; a `Map`'s entries and a `RegExp`'s accessors are no own
// enumerable properties.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Counter extends Map<string, number> {
  bumps = 2;
}
class Tagged extends RegExp {
  tag: string = "t";
}
function main(): number {
  const c = new Counter([["a", 1]]);
  check(JSON.stringify(c) === '{"bumps":2}', 1);
  check(JSON.stringify(new Tagged("a")) === '{"tag":"t"}', 2);
  check(Object.keys(c).join() === "bumps", 3);
  const copy = { bumps: c.bumps };
  check(copy.bumps === 2, 4);
  check("bumps" in c, 5);
  return failed;
}
