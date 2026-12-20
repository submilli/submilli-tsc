// result: 0
// Methods (INT-039): a method of the script's interface is written by name
// (D-246, D-277), by a literal key, by a key of members' names, as a value
// and on a union of two interfaces' objects; the interface's call then runs
// the written function. (PRF-024, D-949) method-slot-write: a write of a
// method is rejected since, so the interfaces declare fields of function
// types (the row's repair), which the objects' methods fill.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface I {
  m: () => number;
  n: (x: number) => number;
}
interface J {
  m: () => number;
  j: number;
}
function pick(b: boolean): I | J {
  return b ? { m() { return 1; }, n(x) { return x; } } : { m() { return 2; }, j: 2 };
}
function main(): number {
  const o: I = {
    m() {
      return 1;
    },
    n(x) {
      return x;
    },
  };
  check(o.m() === 1, 1);
  o.m = () => 3;
  check(o.m() === 3, 2);
  o["n"] = (x: number): number => x * 2;
  check(o.n(4) === 8, 3);
  const k: "m" | "n" = o.m() > 1 ? "m" : "n";
  o[k] = () => 5;
  check(o.m() === 5, 4);
  const g = (o.m = () => 6);
  check(g() === 6 && o.m() === 6, 5);
  const v = pick(false);
  // (PRF-021, D-935) union-member-write: the method is written on each
  // member of the union, narrowed by `in`.
  if ("j" in v) {
    v.m = () => 9;
    check(v.m() === 9 && v.j === 2, 6);
  } else {
    v.m = () => 9;
    check(false, 7);
  }
  return failed;
}
