// result: 0
// `lastIndex` of a subclass of `RegExp` (INT-071; I-629, SUB-2650): JavaScript's
// `lastIndex` is the instance's own data property, which `super.lastIndex`
// does not find (the prototype has none) and a getter of the subclass
// does not hide.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class R extends RegExp {
  viaSuper(): unknown {
    return super.lastIndex;
  }
}
class G extends RegExp {
  get lastIndex(): number {
    return 42;
  }
  set lastIndex(n: number) {}
}
function main(): number {
  const r = new R("a", "g");
  r.test("aa");
  check(r.lastIndex === 1, 1);
  check(r.viaSuper() === undefined, 2);
  const g = new G("a", "g");
  g.test("aa");
  check(g.lastIndex === 1, 3);
  return failed;
}
