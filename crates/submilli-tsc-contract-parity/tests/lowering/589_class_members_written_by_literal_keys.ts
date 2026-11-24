// result: 0
// A class's static field written by a literal key, as its global (an
// assignment, a compound one, an update, a pattern's target), and an
// instance's field and accessor written by name and by a literal key,
// and a static of a numeric name by its number (INT-024's review,
// rounds 3 and 4).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  static s: number = 1;
  static 1: number = 2;
  n: number = 1;
  get g(): number {
    return this.n * 10;
  }
  set g(v: number) {
    this.n = v;
  }
}
function main(): number {
  C["s"] = 3;
  check(C.s === 3, 1);
  C["s"] += 2;
  check(C["s"] === 5, 2);
  C[`s`]++;
  check(C.s === 6, 3);
  [C["s"]] = [10];
  check(C.s === 10, 4);
  C[1] = 3;
  C[1] += 1;
  check(C[1] === 4 && C["1"] === 4, 9);
  const c = new C();
  c.n = 4;
  check(c.n === 4, 5);
  c["n"] = 5;
  check(c["n"] === 5, 6);
  c.g = 7;
  check(c.n === 7 && c.g === 70, 7);
  c["g"] = 2;
  check(c.n === 2, 8);
  return failed;
}
