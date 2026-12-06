// result: 0
// A field over an abstract accessor that redeclares the accessor of a
// class the host makes the objects of (INT-071; I-625, SUB-2649): the
// instance's own property, which every read by the name gives, through
// the subclass's type and through its bases'; a parameter property the
// same. (TypeScript takes the field over the abstract accessor; over
// `Map`'s own accessor it is TS2610.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Named extends Map<string, number> {
  abstract get size(): number;
}
class F extends Named {
  size = 7;
}
abstract class Tagged extends Set<string> {
  abstract get size(): number;
}
class P extends Tagged {
  constructor(public size: number) {
    super();
  }
}
function main(): number {
  const f = new F();
  f.set("a", 1);
  check(f.size === 7, 1);
  const n: Named = f;
  check(n.size === 7, 2);
  const m: Map<string, number> = f;
  check(m.size === 7, 3);
  check(Object.keys(f).join() === "size", 4);
  check(new P(9).size === 9, 5);
  check(f.get("a") === 1, 6);
  return failed;
}
