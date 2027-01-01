// result: 0
// A class's static field read by a literal key in an optional chain
// (`C?.["s"]`, with `??`, `typeof`, `!` and a test of it), through a
// non-null assertion of the class (`C!.s`, read and written), and a
// value of the global scope read the same way (`Math?.["PI"]`)
// (INT-024's review, round 5).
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
  static s = 1;
  static k = true;
  static t: string = "a";
  static n: number | null = 2;
}
function main(): number {
  check((C?.["s"] ?? 5) === 1, 1);
  check(typeof C?.["s"] === "number", 2);
  check(C?.["s"]! === 1, 3);
  check(C?.["k"] === true, 4);
  check(C?.["t"] === "a", 5);
  check(C?.["n"] !== null, 6);
  C!.s = 4;
  check(C!.s === 4 && (C)!.t === "a", 7);
  check(Math?.["PI"] > 3, 8);
  return failed;
}
