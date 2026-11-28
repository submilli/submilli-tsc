// result: 0
// A class that implements a type alias of an object type (INT-076, found by
// its rust review): TypeScript checks the class against the type
// structurally, and JavaScript has nothing of the clause; the class is no
// instance of an interface the tree lists.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type T1 = { x: string; n(): number };
type T2 = T1;
class C1 implements T1 {
  x: string = "a";
  n(): number {
    return this.x.length + 1;
  }
}
class C2 implements T2 {
  x = "bc";
  n(): number {
    return 7;
  }
}
function read(t: T1): number {
  return t.n() + t.x.length;
}
function main(): number {
  const c = new C1();
  check(c.x === "a", 1);
  check(c.n() === 2, 2);
  check(read(c) === 3, 3);
  check(read(new C2()) === 9, 4);
  return failed;
}
