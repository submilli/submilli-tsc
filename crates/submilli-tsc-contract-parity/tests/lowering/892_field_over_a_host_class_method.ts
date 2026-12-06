// result: 0
// A subclass's field over a method of a class the host makes the objects
// of (INT-071; I-625, SUB-2649): the instance's own property, which every
// call by the name reads, through the subclass's type and the base's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C extends Map<string, number> {
  has = (k: string): boolean => k === "x";
}
function main(): number {
  const c = new C();
  const m: Map<string, number> = c;
  check(c.has("x"), 1);
  check(m.has("x"), 2);
  check(!m.has("y"), 3);
  check(Object.keys(c).join() === "has", 4);
  return failed;
}
